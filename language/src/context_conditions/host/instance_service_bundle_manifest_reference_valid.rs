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
pub struct InstanceServiceBundleManifestReferenceValid {
    finding_collector: FindingCollector,
}

impl_context_condition_symtab!(InstanceServiceBundleManifestReferenceValid);
impl VsidlVisitor for InstanceServiceBundleManifestReferenceValid {}

impl SymbolTableChecker for InstanceServiceBundleManifestReferenceValid {
    fn check_service_bundle_instance(
        &mut self,
        symbol_table: &SymbolTable,
        instance: &ServiceBundleInstanceSymbol,
    ) {
        let manifest_name = &instance.ast_node.service_bundle_manifest;
        let enclosing_scope_id = &instance.symbol.enclosing_scope;

        let resolved_symbols: Vec<_> = symbol_table
            .resolve(enclosing_scope_id, manifest_name, false)
            .into_iter()
            .filter(|symbol| matches!(symbol, SymbolKind::ServiceBundleManifest(_)))
            .collect();

        if resolved_symbols.is_empty() {
            self.finding_collector.error(
                FindingId::InstanceServiceBundleManifestReferenceValid,
                format!(
                    "Service bundle instance '{}' references an unknown service bundle manifest '{}'",
                    instance.full_name(symbol_table),
                    manifest_name
                ),
                Some("Service bundle manifest does not exist".to_string()),
                vec![instance.ast_node.service_bundle_manifest_span.clone().into_option()],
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
    use vsidl_v1::syntax::Host;
    use vsidl_v1::syntax::VsidlEntry;
    use vsidl_v1::syntax::host::Vm;
    use vsidl_v1::syntax::host::vm::ServiceBundleInstance;
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;

    #[test]
    fn test_instance_manifest_reference_unknown_error() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut host = Host::new();
        host.name = "MyHost".to_string();

        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        let mut inst = ServiceBundleInstance::new();
        inst.name.push("instance".to_string());
        inst.service_bundle_manifest = "this.does.not.exist".to_string();

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        let mut check = InstanceServiceBundleManifestReferenceValid::default();
        check.check_symbol_table(creator.symbol_table());

        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "references an unknown service bundle manifest 'this.does.not.exist'"
        ));
    }

    #[test]
    fn test_instance_manifest_reference_valid_ok() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut bundle = vsidl_v1::syntax::ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        // Create an apex and manifest
        let mut apex = vsidl_v1::syntax::Apex::new();
        apex.name = "my_apex".to_string();
        let mut manifest = vsidl_v1::syntax::apex::ServiceBundleManifest::new();
        manifest.name = "MyManifest".to_string();
        manifest.service_bundle = ".com.google.sdv.MyService".to_string();
        apex.service_bundle_manifest.push(manifest);
        vsidl_entry.apex.push(apex);

        let mut host = Host::new();
        host.name = "MyHost".to_string();

        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        let mut inst = ServiceBundleInstance::new();
        inst.name.push("instance".to_string());
        inst.service_bundle_manifest = ".com.google.sdv.my_apex.MyManifest".to_string();

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        let mut check = InstanceServiceBundleManifestReferenceValid::default();
        check.check_symbol_table(creator.symbol_table());

        assert!(check.is_ok());
    }
}
