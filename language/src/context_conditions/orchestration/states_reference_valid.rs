/*
 * Copyright (C) 2026 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

use crate::{FindingCollector, FindingId, impl_context_condition_symtab};
use std::collections::HashSet;
use vsidl_v1::span::Span;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;
use vsidl_v1_symbols::specific_symbols::service_bundle_instance_symbol::ServiceBundleInstanceSymbol;
use vsidl_v1_symbols::specific_symbols::vm_symbol::VmSymbol;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Default)]
pub struct OrchestrationStatesReferenceValid {
    finding_collector: FindingCollector,
}

impl_context_condition_symtab!(OrchestrationStatesReferenceValid);
impl VsidlVisitor for OrchestrationStatesReferenceValid {}

impl OrchestrationStatesReferenceValid {
    fn check_list(
        &mut self,
        list: &[String],
        spans: &[Span],
        valid_targets: &HashSet<String>,
        finding_id: FindingId,
        error_template: &str,
    ) {
        for (index, name) in list.iter().enumerate() {
            if !valid_targets.contains(name) {
                self.finding_collector.error(
                    finding_id,
                    error_template.replace("{}", name),
                    Some(format!("'{}' is undefined", name)),
                    vec![spans.get(index).cloned()],
                );
            }
        }
    }
}

impl SymbolTableChecker for OrchestrationStatesReferenceValid {
    fn check_vm(&mut self, symbol_table: &SymbolTable, vm: &VmSymbol) {
        let valid_targets: HashSet<_> =
            vm.groups(symbol_table).iter().map(|g| g.name.clone()).collect();
        let error_msg = format!(
            "Invalid reference '{{}}' in groups_states of VM '{}' orchestration. It must refer to a group in the same VM.",
            vm.name()
        );

        if let Some(orch) = &vm.ast_node.orchestration.clone().into_option() {
            for state in &orch.state {
                if let Some(gs) = &state.groups_states.clone().into_option() {
                    for (list, spans) in [
                        (&gs.create, &gs.create_span),
                        (&gs.start, &gs.start_span),
                        (&gs.destroy, &gs.destroy_span),
                    ] {
                        self.check_list(
                            list,
                            spans,
                            &valid_targets,
                            FindingId::GroupsStatesReferenceValid,
                            &error_msg,
                        );
                    }
                }
            }
        }
    }

    fn check_service_bundle_instance(
        &mut self,
        symbol_table: &SymbolTable,
        instance: &ServiceBundleInstanceSymbol,
    ) {
        let valid_targets: HashSet<_> = instance
            .owning_vm(symbol_table)
            .service_bundle_instances(symbol_table)
            .iter()
            .filter(|other| other.symbol.span == instance.symbol.span)
            .map(|other| other.name().to_string())
            .collect();
        let error_msg = format!(
            "Invalid reference '{{}}' in instances_states of service bundle instance '{}'. It must refer to an instance in the same block.",
            instance.name()
        );

        for state in &instance.ast_node.orchestration.state {
            if let Some(is) = &state.instances_states.clone().into_option() {
                for (list, spans) in [
                    (&is.create, &is.create_span),
                    (&is.start, &is.start_span),
                    (&is.destroy, &is.destroy_span),
                ] {
                    self.check_list(
                        list,
                        spans,
                        &valid_targets,
                        FindingId::InstancesStatesReferenceValid,
                        &error_msg,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FindingSeverity;
    use crate::context_condition::ContextCondition;
    use std::path::PathBuf;
    use vsidl_v1::syntax::host::Vm;
    use vsidl_v1::syntax::host::vm::orchestration::OrchestrationGroup;
    use vsidl_v1::syntax::host::vm::orchestration::OrchestrationState;
    use vsidl_v1::syntax::host::vm::service_bundle_instance::InstanceOrchestration;
    use vsidl_v1::syntax::host::vm::service_bundle_instance::instance_orchestration::OrchestrationState as InstOrchState;
    use vsidl_v1::syntax::host::vm::{
        GroupsStates, InstancesStates, Orchestration, ServiceBundleInstance,
    };
    use vsidl_v1::syntax::{Host, ServiceBundle, VsidlEntry};
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;

    #[test]
    fn test_instances_states_invalid_reference_error() {
        // GIVEN a catalog with invalid reference in instances_states
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "SomeService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut host = Host::new();
        host.name = "host1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm1".to_string();
        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());
        inst.service_bundle_manifest = "SomeService".to_string();

        let mut orch = InstanceOrchestration::new();
        let mut state = InstOrchState::new();
        let mut inst_states = InstancesStates::new();
        inst_states.start.push("unknown-target".to_string());
        inst_states.start_span.push(vsidl_v1::span::Span::default());
        state.instances_states = protobuf::MessageField::some(inst_states);
        orch.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch);

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = OrchestrationStatesReferenceValid::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should have found error
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "Invalid reference 'unknown-target' in instances_states of service bundle instance 'inst1'. It must refer to an instance in the same block."
        ));
    }

    #[test]
    fn test_instances_states_valid_references_instance_orchestration_ok() {
        // GIVEN a catalog with valid references in instance orchestration
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "SomeService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut host = Host::new();
        host.name = "host1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        // Add instances
        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());
        inst.name.push("inst2".to_string());
        inst.service_bundle_manifest = "SomeService".to_string();
        // Give it a non-default span so siblings can be matched
        let block_span = vsidl_v1::span::Span { start: 100, end: 500, ..Default::default() };
        inst.span = protobuf::MessageField::some(block_span);

        let mut orch_inst = InstanceOrchestration::new();
        let mut state = InstOrchState::new();
        let mut inst_states = InstancesStates::new();
        inst_states.start.push("inst1".to_string()); // Reference to self
        inst_states.start_span.push(vsidl_v1::span::Span::default());
        inst_states.destroy.push("inst2".to_string()); // Reference to instance in same block
        inst_states.destroy_span.push(vsidl_v1::span::Span::default());
        state.instances_states = protobuf::MessageField::some(inst_states);
        orch_inst.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch_inst);

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = OrchestrationStatesReferenceValid::default();
        check.check_linked_symbol_table(creator.symbol_table());

        // THEN should be ok
        assert!(check.is_ok());
    }

    #[test]
    fn test_instances_states_valid_references_vm_orchestration_ok() {
        // GIVEN a catalog with valid references in VM orchestration
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "SomeService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut host = Host::new();
        host.name = "host1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        // Add a group
        let mut orch_vm = Orchestration::new();
        let mut group = OrchestrationGroup::new();
        group.name = "group1".to_string();
        orch_vm.group.push(group);

        // Add state to VM orchestration
        let mut state = OrchestrationState::new();
        let mut grp_states = GroupsStates::new();
        grp_states.start.push("group1".to_string()); // Reference to group
        grp_states.start_span.push(vsidl_v1::span::Span::default());
        state.groups_states = protobuf::MessageField::some(grp_states);
        orch_vm.state.push(state);
        vm.orchestration = protobuf::MessageField::some(orch_vm);

        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = OrchestrationStatesReferenceValid::default();
        check.check_linked_symbol_table(creator.symbol_table());

        // THEN should be ok
        assert!(check.is_ok());
    }

    #[test]
    fn test_instances_states_instance_referencing_group_error() {
        // GIVEN a catalog where an instance references a group in its orchestration
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "SomeService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut host = Host::new();
        host.name = "host1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        // Add a group
        let mut orch_vm = Orchestration::new();
        let mut group = OrchestrationGroup::new();
        group.name = "group1".to_string();
        orch_vm.group.push(group);
        vm.orchestration = protobuf::MessageField::some(orch_vm);

        // Add an instance
        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());
        inst.service_bundle_manifest = "SomeService".to_string();

        let mut orch_inst = InstanceOrchestration::new();
        let mut state = InstOrchState::new();
        let mut inst_states = InstancesStates::new();
        inst_states.start.push("group1".to_string()); // Reference to group (INVALID)
        inst_states.start_span.push(vsidl_v1::span::Span::default());
        state.instances_states = protobuf::MessageField::some(inst_states);
        orch_inst.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch_inst);

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = OrchestrationStatesReferenceValid::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should have found error
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "Invalid reference 'group1' in instances_states of service bundle instance 'inst1'. It must refer to an instance in the same block."
        ));
    }

    #[test]
    fn test_instances_states_invalid_vm_reference_error() {
        // GIVEN a catalog with invalid reference in VM orchestration
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut host = Host::new();
        host.name = "host1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        // Add state to VM orchestration
        let mut orch_vm = Orchestration::new();
        let mut state = OrchestrationState::new();
        let mut grp_states = GroupsStates::new();
        grp_states.start.push("unknown-group".to_string());
        grp_states.start_span.push(vsidl_v1::span::Span::default());
        state.groups_states = protobuf::MessageField::some(grp_states);
        orch_vm.state.push(state);
        vm.orchestration = protobuf::MessageField::some(orch_vm);

        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = OrchestrationStatesReferenceValid::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should have found error with E41D
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "Invalid reference 'unknown-group' in groups_states of VM 'vm1' orchestration. It must refer to a group in the same VM."
        ));
    }
}
