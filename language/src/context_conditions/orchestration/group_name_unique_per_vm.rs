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

use crate::{impl_context_condition_symtab, FindingCollector, FindingId};
use std::collections::HashMap;
use vsidl_v1::span::Span;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;
use vsidl_v1_symbols::specific_symbols::vm_symbol::VmSymbol;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Default)]
pub struct GroupNameUniquePerVm {
    finding_collector: FindingCollector,
}

impl_context_condition_symtab!(GroupNameUniquePerVm);
impl VsidlVisitor for GroupNameUniquePerVm {}

impl SymbolTableChecker for GroupNameUniquePerVm {
    fn check_vm(&mut self, symbol_table: &SymbolTable, vm: &VmSymbol) {
        let mut seen_group_names: HashMap<String, Vec<Option<Span>>> = HashMap::new();

        for group in vm.groups(symbol_table) {
            seen_group_names
                .entry(group.name.clone())
                .or_default()
                .push(group.span.clone().into_option());
        }

        for (name, spans) in seen_group_names {
            if spans.len() > 1 {
                self.finding_collector.error(
                    FindingId::GroupNameUniquePerVm,
                    format!(
                        "Orchestration group name '{}' is used multiple times in VM '{}'. Group names must be unique per VM.",
                        name, vm.name
                    ),
                    Some("Duplicate group name in this VM".to_string()),
                    spans,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context_condition::ContextCondition;
    use crate::FindingSeverity;
    use std::path::PathBuf;
    use vsidl_v1::syntax::host::vm::orchestration::OrchestrationGroup;
    use vsidl_v1::syntax::host::vm::Orchestration;
    use vsidl_v1::syntax::host::Vm;
    use vsidl_v1::syntax::{Host, VsidlEntry};
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;
    use vsidl_v1_symbols::symbol_table_linker::SymbolTableLinker;

    #[test]
    fn test_group_name_duplicate_per_vm_error() {
        // GIVEN a catalog with a VM having two groups with same name
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut host = Host::new();
        host.name = "host1".to_string();

        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        let mut orch = Orchestration::new();
        let mut group1 = OrchestrationGroup::new();
        group1.name = "group1".to_string();
        orch.group.push(group1);

        let mut group2 = OrchestrationGroup::new();
        group2.name = "group1".to_string(); // Duplicate name
        orch.group.push(group2);

        vm.orchestration = protobuf::MessageField::some(orch);
        host.vm.push(vm);
        vsidl_entry.host.push(host);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        // WHEN executing context condition
        let mut check = GroupNameUniquePerVm::default();
        check.check_linked_symbol_table(linker.symbol_table());

        // THEN should have found error
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "Orchestration group name 'group1' is used multiple times in VM 'vm1'"
        ));
    }

    #[test]
    fn test_group_name_unique_per_vm_ok() {
        // GIVEN a catalog with unique group names per VM
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut host = Host::new();
        host.name = "host1".to_string();

        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        let mut orch = Orchestration::new();
        let mut group1 = OrchestrationGroup::new();
        group1.name = "group1".to_string();
        orch.group.push(group1);

        let mut group2 = OrchestrationGroup::new();
        group2.name = "group2".to_string();
        orch.group.push(group2);

        vm.orchestration = protobuf::MessageField::some(orch);
        host.vm.push(vm);
        vsidl_entry.host.push(host);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        // WHEN executing context condition
        let mut check = GroupNameUniquePerVm::default();
        check.check_linked_symbol_table(linker.symbol_table());

        // THEN should be ok
        assert!(check.is_ok());
    }
}
