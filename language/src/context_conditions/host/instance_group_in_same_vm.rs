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
use vsidl_v1_common::visitors::visitor::VsidlVisitor;
use vsidl_v1_symbols::specific_symbols::service_bundle_instance_symbol::ServiceBundleInstanceSymbol;
use vsidl_v1_symbols::symbol::SymbolKind;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Default)]
pub struct InstanceGroupInSameVm {
    finding_collector: FindingCollector,
}

impl_context_condition_symtab!(InstanceGroupInSameVm);
impl VsidlVisitor for InstanceGroupInSameVm {}

impl SymbolTableChecker for InstanceGroupInSameVm {
    fn check_service_bundle_instance(
        &mut self,
        symbol_table: &SymbolTable,
        instance: &ServiceBundleInstanceSymbol,
    ) {
        let instance_vm = instance.owning_vm(symbol_table);

        for (index, group_name) in instance.ast_node.group.iter().enumerate() {
            // Manually resolve the group name relative to the instance's scope
            let resolved_groups: Vec<_> = symbol_table
                .resolve(&instance.symbol.enclosing_scope, group_name, false)
                .into_iter()
                .filter(|s| matches!(s, SymbolKind::Group(_)))
                .collect();

            if let Some(SymbolKind::Group(group)) = resolved_groups.first() {
                let group_vm = group.owning_vm(symbol_table);

                if instance_vm.id() != group_vm.id() {
                    self.finding_collector.error(
                        FindingId::InstanceGroupInSameVm,
                        format!(
                            "Service bundle instance '{}' in VM '{}' references orchestrator group '{}' which is in VM '{}'. Groups must be in the same VM.",
                            instance.full_name(symbol_table),
                            instance_vm.name,
                            group.name,
                            group_vm.name
                        ),
                        Some(format!("Group '{}' is in a different VM", group.name)),
                        vec![instance.ast_node.group_span.get(index).cloned()],
                    );
                }
            } else {
                self.finding_collector.error(
                    FindingId::OrchestratorGroupDoesNotExist,
                    format!(
                        "Service bundle instance '{}' references orchestrator group '{}' which does not exist.",
                        instance.full_name(symbol_table),
                        group_name
                    ),
                    Some("Group does not exist".to_string()),
                    vec![instance.ast_node.group_span.get(index).cloned()],
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context_condition::ContextCondition;
    use std::path::PathBuf;
    use vsidl_v1::syntax::host::Vm;
    use vsidl_v1::syntax::host::vm::Orchestration;
    use vsidl_v1::syntax::host::vm::ServiceBundleInstance;
    use vsidl_v1::syntax::host::vm::orchestration::OrchestrationGroup;
    use vsidl_v1::syntax::{Host, ServiceBundle, VsidlEntry};
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;

    #[test]
    fn test_instance_group_same_vm_ok() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut host = Host::new();
        host.name = "host1".to_string();

        let mut vm1 = Vm::new();
        vm1.name = "vm1".to_string();

        let mut orch1 = Orchestration::new();
        let mut group1 = OrchestrationGroup::new();
        group1.name = "group1".to_string();
        orch1.group.push(group1);
        vm1.orchestration = protobuf::MessageField::some(orch1);

        let mut inst1 = ServiceBundleInstance::new();
        inst1.name.push("inst1".to_string());
        inst1.service_bundle_manifest = "SomeService".to_string();
        inst1.group.push("group1".to_string());
        vm1.service_bundle_instance.push(inst1);

        host.vm.push(vm1);
        vsidl_entry.host.push(host);

        let mut bundle = ServiceBundle::new();
        bundle.name = "SomeService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = InstanceGroupInSameVm::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should be ok
        assert!(check.is_ok());
    }

    #[test]
    fn test_instance_group_different_vm_error() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut host = Host::new();
        host.name = "host1".to_string();

        // VM1 with group1
        let mut vm1 = Vm::new();
        vm1.name = "vm1".to_string();

        let mut orch1 = Orchestration::new();
        let mut group1 = OrchestrationGroup::new();
        group1.name = "group1".to_string();
        orch1.group.push(group1);
        vm1.orchestration = protobuf::MessageField::some(orch1);
        host.vm.push(vm1);

        // VM2 with inst1 referencing group1 in VM1
        let mut vm2 = Vm::new();
        vm2.name = "vm2".to_string();

        let mut inst1 = ServiceBundleInstance::new();
        inst1.name.push("inst1".to_string());
        inst1.service_bundle_manifest = "SomeService".to_string();
        inst1.group.push(".sdv.test.host1.vm1.group1".to_string());
        vm2.service_bundle_instance.push(inst1);
        host.vm.push(vm2);

        vsidl_entry.host.push(host);

        let mut bundle = ServiceBundle::new();
        bundle.name = "SomeService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = InstanceGroupInSameVm::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should have error
        assert!(!check.is_ok());
        assert_eq!(check.finding_collector.findings().len(), 1);
        assert_eq!(
            check.finding_collector.findings()[0].message,
            "Service bundle instance 'sdv.test.host1.vm2.inst1' in VM 'vm2' references orchestrator group 'group1' which is in VM 'vm1'. Groups must be in the same VM."
        );
    }

    #[test]
    fn test_instance_group_does_not_exist_error() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut host = Host::new();
        host.name = "host1".to_string();

        let mut vm1 = Vm::new();
        vm1.name = "vm1".to_string();

        let mut inst1 = ServiceBundleInstance::new();
        inst1.name.push("inst1".to_string());
        inst1.service_bundle_manifest = "SomeService".to_string();
        inst1.group.push("nonexistent_group".to_string());
        vm1.service_bundle_instance.push(inst1);

        host.vm.push(vm1);
        vsidl_entry.host.push(host);

        let mut bundle = ServiceBundle::new();
        bundle.name = "SomeService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = InstanceGroupInSameVm::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should have error
        assert!(!check.is_ok());
        assert_eq!(check.finding_collector.findings().len(), 1);
        assert_eq!(
            check.finding_collector.findings()[0].message,
            "Service bundle instance 'sdv.test.host1.vm1.inst1' references orchestrator group 'nonexistent_group' which does not exist."
        );
    }
}
