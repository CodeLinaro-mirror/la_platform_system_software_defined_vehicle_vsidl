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
use vsidl_v1_symbols::specific_symbols::orchestration_group_symbol::OrchestrationGroupSymbol;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Default)]
pub struct OrchestrationGroupEmpty {
    finding_collector: FindingCollector,
}

impl_context_condition_symtab!(OrchestrationGroupEmpty);
impl VsidlVisitor for OrchestrationGroupEmpty {}

impl SymbolTableChecker for OrchestrationGroupEmpty {
    fn check_group(&mut self, symbol_table: &SymbolTable, group: &OrchestrationGroupSymbol) {
        if group.subgroups(symbol_table).is_empty() && group.instances(symbol_table).is_empty() {
            self.finding_collector.warn(
                FindingId::OrchestrationGroupEmpty,
                format!(
                    "Orchestration group '{}' has no service bundle instances and no subgroups.",
                    group.ast_node.name
                ),
                Some("Group is unused".to_string()),
                vec![group.ast_node.span.clone().into_option()],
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
    use vsidl_v1::syntax::ServiceBundle;
    use vsidl_v1::syntax::host::Vm;
    use vsidl_v1::syntax::host::vm::Orchestration;
    use vsidl_v1::syntax::host::vm::ServiceBundleInstance;
    use vsidl_v1::syntax::host::vm::orchestration::OrchestrationGroup;
    use vsidl_v1::syntax::{Host, VsidlEntry};
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;
    use vsidl_v1_symbols::symbol_table_linker::SymbolTableLinker;

    fn setup_catalog(orch: Orchestration, instances: Vec<ServiceBundleInstance>) -> Catalog {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyBundle".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut host = Host::new();
        host.name = "host1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        vm.orchestration = protobuf::MessageField::some(orch);
        for inst in instances {
            vm.service_bundle_instance.push(inst);
        }

        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        catalog
    }

    #[test]
    fn test_group_empty_warning() {
        let mut orch = Orchestration::new();
        let mut group = OrchestrationGroup::new();
        group.name = "empty_group".to_string();
        orch.group.push(group);

        let catalog = setup_catalog(orch, vec![]);
        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut check = OrchestrationGroupEmpty::default();
        check.check_linked_symbol_table(linker.symbol_table());

        assert!(check.is_ok());
        assert!(check.any_finding_contains(
            FindingSeverity::Warn,
            "Orchestration group 'empty_group' has no service bundle instances and no subgroups"
        ));
    }

    #[test]
    fn test_group_with_instance_ok() {
        let mut orch = Orchestration::new();
        let mut group = OrchestrationGroup::new();
        group.name = "used_group".to_string();
        orch.group.push(group);

        let mut instance = ServiceBundleInstance::new();
        instance.name.push("inst1".to_string());
        instance.service_bundle_manifest = "sdv.test.MyBundle".to_string();
        instance.group.push("used_group".to_string());

        let catalog = setup_catalog(orch, vec![instance]);
        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut check = OrchestrationGroupEmpty::default();
        check.check_linked_symbol_table(linker.symbol_table());

        assert!(check.is_ok());
        assert!(!check.has_findings());
    }

    #[test]
    fn test_group_with_subgroup_ok() {
        let mut orch = Orchestration::new();
        let mut group1 = OrchestrationGroup::new();
        group1.name = "parent_group".to_string();

        let mut group2 = OrchestrationGroup::new();
        group2.name = "child_group".to_string();
        group2.subgroup_of.push("parent_group".to_string());

        orch.group.push(group1);
        orch.group.push(group2);

        let catalog = setup_catalog(orch, vec![]);
        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut check = OrchestrationGroupEmpty::default();
        check.check_linked_symbol_table(linker.symbol_table());

        assert!(check.is_ok());
        // child_group is empty, so it will warn. parent_group is NOT empty.
        let mut found_parent = false;
        let mut found_child = false;
        for finding in check.finding_collector.findings() {
            if finding.message.contains("'parent_group'") {
                found_parent = true;
            }
            if finding.message.contains("'child_group'") {
                found_child = true;
            }
        }
        assert!(!found_parent);
        assert!(found_child);
    }
}
