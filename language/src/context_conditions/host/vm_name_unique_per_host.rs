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
use std::collections::HashMap;
use vsidl_v1::span::Span;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;
use vsidl_v1_symbols::specific_symbols::host_symbol::HostSymbol;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Default)]
pub struct VmNameUniquePerHost {
    finding_collector: FindingCollector,
}

impl_context_condition_symtab!(VmNameUniquePerHost);
impl VsidlVisitor for VmNameUniquePerHost {}

impl SymbolTableChecker for VmNameUniquePerHost {
    fn check_host(&mut self, symbol_table: &SymbolTable, host: &HostSymbol) {
        let mut seen_vm_names: HashMap<String, Vec<Option<Span>>> = HashMap::new();

        for vm in host.vms(symbol_table) {
            seen_vm_names
                .entry(vm.name.clone())
                .or_default()
                .push(vm.name_span.clone().into_option());
        }

        for (name, spans) in seen_vm_names {
            if spans.len() > 1 {
                self.finding_collector.error(
                    FindingId::VmNameUniquePerHost,
                    format!(
                        "VM name '{}' is used multiple times in host '{}'. VM names must be unique per host.",
                        name, host.name
                    ),
                    Some("Duplicate VM name in this host".to_string()),
                    spans,
                );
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
    use vsidl_v1::syntax::{Host, VsidlEntry};
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;

    #[test]
    fn test_vm_name_duplicate_per_host_error() {
        // GIVEN a catalog with a host having two VMs with same name
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut host = Host::new();
        host.name = "physical-host-1".to_string();

        let mut vm1 = Vm::new();
        vm1.name = "sdv-core".to_string();
        host.vm.push(vm1);

        let mut vm2 = Vm::new();
        vm2.name = "sdv-core".to_string();
        host.vm.push(vm2);

        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = VmNameUniquePerHost::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should have found error
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "VM name 'sdv-core' is used multiple times in host 'physical-host-1'"
        ));
        assert!(check.is_err());
    }

    #[test]
    fn test_vm_name_unique_per_host_ok() {
        // GIVEN a catalog with unique VM names per host
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut host = Host::new();
        host.name = "physical-host-1".to_string();

        let mut vm1 = Vm::new();
        vm1.name = "sdv-core".to_string();
        host.vm.push(vm1);

        let mut vm2 = Vm::new();
        vm2.name = "sdv-ivi".to_string();
        host.vm.push(vm2);

        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = VmNameUniquePerHost::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should be ok
        assert!(check.is_ok());
    }

    #[test]
    fn test_same_vm_name_on_different_hosts_ok() {
        // GIVEN a catalog with same VM name on different hosts
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut host1 = Host::new();
        host1.name = "host-1".to_string();
        let mut vm1 = Vm::new();
        vm1.name = "sdv-core".to_string();
        host1.vm.push(vm1);
        vsidl_entry.host.push(host1);

        let mut host2 = Host::new();
        host2.name = "host-2".to_string();
        let mut vm2 = Vm::new();
        vm2.name = "sdv-core".to_string();
        host2.vm.push(vm2);
        vsidl_entry.host.push(host2);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = VmNameUniquePerHost::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should be ok
        assert!(check.is_ok());
    }
}
