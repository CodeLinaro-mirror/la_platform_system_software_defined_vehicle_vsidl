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
use vsidl_v1_common::visitors::visitor::VsidlVisitor;
use vsidl_v1_symbols::specific_symbols::service_bundle_instance_symbol::ServiceBundleInstanceSymbol;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Default)]
pub struct OrchestrationInstanceNeverStarted {
    finding_collector: FindingCollector,
}

impl_context_condition_symtab!(OrchestrationInstanceNeverStarted);
impl VsidlVisitor for OrchestrationInstanceNeverStarted {}

impl SymbolTableChecker for OrchestrationInstanceNeverStarted {
    fn check_service_bundle_instance(
        &mut self,
        symbol_table: &SymbolTable,
        instance: &ServiceBundleInstanceSymbol,
    ) {
        let has_orchestration_configured =
            !instance.ast_node.group.is_empty() || instance.ast_node.orchestration.is_some();

        if !has_orchestration_configured {
            // This case is handled by instance_no_group_no_orch
            return;
        }

        let mut is_started = false;

        // 1. Check if the instance is explicitly started in its own config
        if let Some(orch) = &instance.ast_node.orchestration.clone().into_option() {
            for state in &orch.state {
                if let Some(is) = &state.instances_states.clone().into_option() {
                    for start_inst in &is.start {
                        if instance.ast_node.name.contains(start_inst) {
                            is_started = true;
                            break;
                        }
                    }
                }
                if is_started {
                    break;
                }
            }
        }

        // 2. Check if the instance is started via its groups or supergroups
        if !is_started {
            let vm = instance.owning_vm(symbol_table);
            let mut started_groups = HashSet::new();

            if let Some(vm_orch) = &vm.ast_node.orchestration.clone().into_option() {
                for state in &vm_orch.state {
                    if let Some(gs) = &state.groups_states.clone().into_option() {
                        for start_group in &gs.start {
                            started_groups.insert(start_group.clone());
                        }
                    }
                }
            }

            let mut groups_to_check: Vec<_> = instance.groups(symbol_table);
            let mut checked_groups = HashSet::new();

            while let Some(group) = groups_to_check.pop() {
                if !checked_groups.insert(group.name().to_string()) {
                    continue; // Avoid cycles
                }
                if started_groups.contains(&group.name()) {
                    is_started = true;
                    break;
                }
                for supergroup in group.supergroups(symbol_table) {
                    groups_to_check.push(supergroup);
                }
            }
        }

        if !is_started {
            let names = instance.ast_node.name.join(", ");
            self.finding_collector.warn(
                FindingId::OrchestrationInstanceNeverStarted,
                format!(
                    "Service Bundle instance '{}' has orchestration configured but is never started. Neither its own configuration nor any of its groups specify a 'start' state.",
                    names
                ),
                Some("Instance is never started. Neither its own configuration nor any of its groups specify a 'start' state.".to_string()),
                vec![instance.ast_node.span.clone().into_option()],
            );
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
    use vsidl_v1::syntax::host::vm::GroupsStates;
    use vsidl_v1::syntax::host::vm::InstancesStates;
    use vsidl_v1::syntax::host::vm::Orchestration as VmOrchestration;
    use vsidl_v1::syntax::host::vm::ServiceBundleInstance;
    use vsidl_v1::syntax::host::vm::orchestration::OrchestrationGroup;
    use vsidl_v1::syntax::host::vm::orchestration::OrchestrationState as VmOrchestrationState;
    use vsidl_v1::syntax::host::vm::service_bundle_instance::InstanceOrchestration;
    use vsidl_v1::syntax::host::vm::service_bundle_instance::instance_orchestration::OrchestrationState as InstOrchestrationState;
    use vsidl_v1::syntax::{Host, ServiceBundle, VsidlEntry};
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;
    use vsidl_v1_symbols::symbol_table_linker::SymbolTableLinker;

    #[test]
    fn test_instance_never_started_warning() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut host = Host::new();
        host.name = "host1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());
        inst.service_bundle_manifest = "MyService".to_string();

        let mut orch = InstanceOrchestration::new();
        let mut state = InstOrchestrationState::new();
        let mut inst_states = InstancesStates::new();
        inst_states.create.push("inst1".to_string()); // Only create, no start
        state.instances_states = protobuf::MessageField::some(inst_states);
        orch.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch);

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut check = OrchestrationInstanceNeverStarted::default();
        check.check_linked_symbol_table(linker.symbol_table());

        assert!(check.is_ok());
        assert!(check.any_finding_contains(
            FindingSeverity::Warn,
            "Service Bundle instance 'inst1' has orchestration configured but is never started"
        ));
    }

    #[test]
    fn test_instance_started_by_own_config_ok() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut host = Host::new();
        host.name = "host1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());
        inst.service_bundle_manifest = "MyService".to_string();

        let mut orch = InstanceOrchestration::new();
        let mut state = InstOrchestrationState::new();
        let mut inst_states = InstancesStates::new();
        inst_states.start.push("inst1".to_string());
        state.instances_states = protobuf::MessageField::some(inst_states);
        orch.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch);

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut check = OrchestrationInstanceNeverStarted::default();
        check.check_linked_symbol_table(linker.symbol_table());

        assert!(check.is_ok());
        assert!(!check.has_findings());
    }

    #[test]
    fn test_instance_started_by_group_ok() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut host = Host::new();
        host.name = "host1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        let mut vm_orch = VmOrchestration::new();
        let mut group = OrchestrationGroup::new();
        group.name = "my_group".to_string();
        vm_orch.group.push(group);

        let mut state = VmOrchestrationState::new();
        let mut groups_states = GroupsStates::new();
        groups_states.start.push("my_group".to_string());
        state.groups_states = protobuf::MessageField::some(groups_states);
        vm_orch.state.push(state);

        vm.orchestration = protobuf::MessageField::some(vm_orch);

        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());
        inst.service_bundle_manifest = "MyService".to_string();
        inst.group.push("my_group".to_string());

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut check = OrchestrationInstanceNeverStarted::default();
        check.check_linked_symbol_table(linker.symbol_table());

        assert!(check.is_ok());
        assert!(!check.has_findings());
    }

    #[test]
    fn test_instance_started_by_supergroup_ok() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut host = Host::new();
        host.name = "host1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        let mut vm_orch = VmOrchestration::new();
        let mut group1 = OrchestrationGroup::new();
        group1.name = "super_group".to_string();

        let mut group2 = OrchestrationGroup::new();
        group2.name = "sub_group".to_string();
        group2.subgroup_of.push("super_group".to_string());

        vm_orch.group.push(group1);
        vm_orch.group.push(group2);

        let mut state = VmOrchestrationState::new();
        let mut groups_states = GroupsStates::new();
        groups_states.start.push("super_group".to_string()); // Supergroup started
        state.groups_states = protobuf::MessageField::some(groups_states);
        vm_orch.state.push(state);

        vm.orchestration = protobuf::MessageField::some(vm_orch);

        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());
        inst.service_bundle_manifest = "MyService".to_string();
        inst.group.push("sub_group".to_string());

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut check = OrchestrationInstanceNeverStarted::default();
        check.check_linked_symbol_table(linker.symbol_table());

        assert!(check.is_ok());
        assert!(!check.has_findings());
    }
}
