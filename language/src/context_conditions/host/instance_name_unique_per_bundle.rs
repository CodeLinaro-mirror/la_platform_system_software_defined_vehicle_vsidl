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
use vsidl_v1_symbols::specific_symbols::service_bundle_instance_symbol::ServiceBundleInstanceSymbol;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Default)]
pub struct InstanceNameUniquePerBundle {
    finding_collector: FindingCollector,
    // Maps (VM FQN, VM Name, APEX FQN, Service Bundle FQN) to (instance name -> list of spans)
    fqins: HashMap<(String, String, String, String), HashMap<String, Vec<Option<Span>>>>,
}

impl_context_condition_symtab!(InstanceNameUniquePerBundle);
impl VsidlVisitor for InstanceNameUniquePerBundle {}

impl SymbolTableChecker for InstanceNameUniquePerBundle {
    fn check_service_bundle_instance(
        &mut self,
        symbol_table: &SymbolTable,
        instance: &ServiceBundleInstanceSymbol,
    ) {
        // Get the service bundle this instance refers to.
        // Since we are in the Linked state, we can use the service_bundle_id.
        let bundle_symbol = match instance.service_bundle(symbol_table) {
            Some(s) => s,
            None => return,
        };

        let bundle_fqn = bundle_symbol.full_name(symbol_table);

        // Get APEX FQN from the instance's manifest.
        let apex_fqn = instance
            .manifest(symbol_table)
            .map(|manifest| manifest.owning_apex(symbol_table).full_name(symbol_table))
            .unwrap_or_default();

        // Get VM FQN and name from the enclosing scope of the instance.
        let vm_symbol = instance
            .symbol
            .enclosing_scope(symbol_table)
            .spanning_symbol
            .map(|symbol_id| symbol_table.get_symbol(&symbol_id).unwrap());

        let vm_fqn = vm_symbol.map(|s| s.full_name(symbol_table)).unwrap_or_default();
        let vm_name = vm_symbol.map(|s| s.name()).unwrap_or_default();

        self.fqins
            .entry((vm_fqn, vm_name, apex_fqn, bundle_fqn))
            .or_default()
            .entry(instance.symbol.name.clone())
            .or_default()
            .push(instance.name_span.first().cloned());
    }

    fn after_checks(&mut self, _symbol_table: &SymbolTable) {
        for ((_vm_fqn, vm_name, apex_fqn, bundle_fqn), instance_names) in &self.fqins {
            for (instance_name, spans) in instance_names {
                if spans.len() > 1 {
                    self.finding_collector.error(
                        FindingId::InstanceNameUniquePerBundle,
                        format!(
                            "Service bundle instance name '{}' is used multiple times for service bundle '{}' in VM '{}' and APEX '{}'. Instance names must be unique per the combination of VM, APEX, and service bundle.",
                            instance_name, bundle_fqn, vm_name, apex_fqn
                        ),
                        Some("Duplicate instance name for service bundle".to_string()),
                        spans.clone(),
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
    use vsidl_v1::syntax::host::vm::ServiceBundleInstance;
    use vsidl_v1::syntax::{Host, ServiceBundle, VsidlEntry};
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;
    use vsidl_v1_symbols::symbol_table_linker::SymbolTableLinker;

    fn create_base_vsidl_entry() -> VsidlEntry {
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut apex = vsidl_v1::syntax::Apex::new();
        apex.name = "my_apex".to_string();
        let mut manifest = vsidl_v1::syntax::apex::ServiceBundleManifest::new();
        manifest.name = "MyService".to_string();
        manifest.service_bundle = ".com.google.sdv.MyService".to_string();
        apex.service_bundle_manifest.push(manifest);
        vsidl_entry.apex.push(apex);
        vsidl_entry
    }

    fn create_catalog(vsidl_entry: VsidlEntry) -> Catalog {
        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));
        catalog
    }

    fn create_symbol_table(catalog: &Catalog) -> SymbolTable {
        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();
        linker.into_symbol_table()
    }

    #[test]
    fn test_instance_name_duplicate_per_vm_and_bundle_error() {
        // GIVEN a catalog where two instances of same bundle share same name in SAME VM
        let mut vsidl_entry = create_base_vsidl_entry();

        let mut host = Host::new();
        host.name = "host-1".to_string();

        let mut vm = Vm::new();
        vm.name = "vm-1".to_string();

        let mut inst1 = ServiceBundleInstance::new();
        inst1.name.push("inst1".to_string());
        inst1.service_bundle_manifest = ".com.google.sdv.my_apex.MyService".to_string();
        vm.service_bundle_instance.push(inst1);

        let mut inst2 = ServiceBundleInstance::new();
        inst2.name.push("inst1".to_string()); // Duplicate name in same VM
        inst2.service_bundle_manifest = ".com.google.sdv.my_apex.MyService".to_string();
        vm.service_bundle_instance.push(inst2);

        host.vm.push(vm);
        vsidl_entry.host.push(host);

        let catalog = create_catalog(vsidl_entry);
        let symbol_table = create_symbol_table(&catalog);

        // WHEN executing context condition
        let mut check = InstanceNameUniquePerBundle::default();
        check.check_symbol_table(&symbol_table);

        // THEN should have found error
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "Service bundle instance name 'inst1' is used multiple times for service bundle 'com.google.sdv.MyService' in VM 'vm-1' and APEX 'com.google.sdv.my_apex'"
        ));
        assert!(check.is_err());
    }

    #[test]
    fn test_instance_name_same_name_different_vms_ok() {
        // GIVEN a catalog where two instances of same bundle share same name but in DIFFERENT VMs
        let mut vsidl_entry = create_base_vsidl_entry();

        let mut host = Host::new();
        host.name = "host-1".to_string();

        let mut vm1 = Vm::new();
        vm1.name = "vm-1".to_string();
        let mut inst1 = ServiceBundleInstance::new();
        inst1.name.push("inst1".to_string());
        inst1.service_bundle_manifest = ".com.google.sdv.my_apex.MyService".to_string();
        vm1.service_bundle_instance.push(inst1);
        host.vm.push(vm1);

        let mut vm2 = Vm::new();
        vm2.name = "vm-2".to_string();
        let mut inst2 = ServiceBundleInstance::new();
        inst2.name.push("inst1".to_string()); // Same name, but different VM
        inst2.service_bundle_manifest = ".com.google.sdv.my_apex.MyService".to_string();
        vm2.service_bundle_instance.push(inst2);
        host.vm.push(vm2);

        vsidl_entry.host.push(host);

        let catalog = create_catalog(vsidl_entry);
        let symbol_table = create_symbol_table(&catalog);

        // WHEN executing context condition
        let mut check = InstanceNameUniquePerBundle::default();
        check.check_symbol_table(&symbol_table);

        // THEN should be ok
        assert!(check.is_ok());
    }

    #[test]
    fn test_instance_name_unique_per_bundle_ok() {
        // GIVEN a catalog where instances of same bundle have unique names
        let mut vsidl_entry = create_base_vsidl_entry();

        let mut host = Host::new();
        host.name = "host-1".to_string();

        let mut vm = Vm::new();
        vm.name = "vm-1".to_string();

        let mut inst1 = ServiceBundleInstance::new();
        inst1.name.push("inst1".to_string());
        inst1.service_bundle_manifest = ".com.google.sdv.my_apex.MyService".to_string();
        vm.service_bundle_instance.push(inst1);

        let mut inst2 = ServiceBundleInstance::new();
        inst2.name.push("inst2".to_string());
        inst2.service_bundle_manifest = ".com.google.sdv.my_apex.MyService".to_string();
        vm.service_bundle_instance.push(inst2);

        host.vm.push(vm);
        vsidl_entry.host.push(host);

        let catalog = create_catalog(vsidl_entry);
        let symbol_table = create_symbol_table(&catalog);

        // WHEN executing context condition
        let mut check = InstanceNameUniquePerBundle::default();
        check.check_symbol_table(&symbol_table);

        // THEN should be ok
        assert!(check.is_ok());
    }

    #[test]
    fn test_same_instance_name_for_different_bundles_ok() {
        // GIVEN a catalog where instances of different bundles share same name
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut bundle1 = ServiceBundle::new();
        bundle1.name = "Service1".to_string();
        vsidl_entry.service_bundle.push(bundle1);

        let mut bundle2 = ServiceBundle::new();
        bundle2.name = "Service2".to_string();
        vsidl_entry.service_bundle.push(bundle2);

        let mut apex = vsidl_v1::syntax::Apex::new();
        apex.name = "my_apex".to_string();
        let mut manifest1 = vsidl_v1::syntax::apex::ServiceBundleManifest::new();
        manifest1.name = "Service1".to_string();
        manifest1.service_bundle = ".com.google.sdv.Service1".to_string();
        apex.service_bundle_manifest.push(manifest1);
        let mut manifest2 = vsidl_v1::syntax::apex::ServiceBundleManifest::new();
        manifest2.name = "Service2".to_string();
        manifest2.service_bundle = ".com.google.sdv.Service2".to_string();
        apex.service_bundle_manifest.push(manifest2);
        vsidl_entry.apex.push(apex);

        let mut host = Host::new();
        host.name = "host-1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm-1".to_string();

        let mut inst1 = ServiceBundleInstance::new();
        inst1.name.push("inst-shared".to_string());
        inst1.service_bundle_manifest = ".com.google.sdv.my_apex.Service1".to_string();
        vm.service_bundle_instance.push(inst1);

        let mut inst2 = ServiceBundleInstance::new();
        inst2.name.push("inst-shared".to_string());
        inst2.service_bundle_manifest = ".com.google.sdv.my_apex.Service2".to_string();
        vm.service_bundle_instance.push(inst2);

        host.vm.push(vm);
        vsidl_entry.host.push(host);

        let catalog = create_catalog(vsidl_entry);
        let symbol_table = create_symbol_table(&catalog);

        // WHEN executing context condition
        let mut check = InstanceNameUniquePerBundle::default();
        check.check_symbol_table(&symbol_table);

        // THEN should be ok
        assert!(check.is_ok());
    }
}
