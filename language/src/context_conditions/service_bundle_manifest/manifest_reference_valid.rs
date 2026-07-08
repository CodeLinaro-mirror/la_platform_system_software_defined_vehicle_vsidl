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
use vsidl_v1_symbols::specific_symbols::service_bundle_manifest_symbol::ServiceBundleManifestSymbol;
use vsidl_v1_symbols::symbol::SymbolKind;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Default)]
pub struct ServiceBundleManifestReferenceValid {
    finding_collector: FindingCollector,
}

impl_context_condition_symtab!(ServiceBundleManifestReferenceValid);
impl VsidlVisitor for ServiceBundleManifestReferenceValid {}

impl SymbolTableChecker for ServiceBundleManifestReferenceValid {
    fn check_apex_service_bundle_manifest(
        &mut self,
        symbol_table: &SymbolTable,
        manifest: &ServiceBundleManifestSymbol,
    ) {
        let bundle_name = &manifest.ast_node.service_bundle; // This is the field in the manifest AST node
        let enclosing_scope_id = &manifest.symbol.enclosing_scope;

        // Resolve the service bundle name
        let resolved_symbols: Vec<_> = symbol_table
            .resolve(enclosing_scope_id, bundle_name, false)
            .into_iter()
            .filter(|symbol| matches!(symbol, SymbolKind::ServiceBundle(_)))
            .collect();

        if resolved_symbols.is_empty() {
            self.finding_collector.error(
                FindingId::ServiceBundleManifestReferenceValid,
                format!(
                    "Service bundle manifest '{}' references an unknown service bundle '{}'",
                    manifest.full_name(symbol_table),
                    bundle_name
                ),
                Some(format!("Service bundle '{}' does not exist", bundle_name)),
                vec![manifest.service_bundle_span.clone().into_option()],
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
    use vsidl_v1::syntax::Apex;
    use vsidl_v1::syntax::ServiceBundle;
    use vsidl_v1::syntax::VsidlEntry;
    use vsidl_v1::syntax::apex::ServiceBundleManifest;
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;

    #[test]
    fn test_manifest_reference_unknown_error() {
        // GIVEN a catalog with a manifest referencing an unknown service bundle
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut apex = Apex::new();
        apex.name = "my_apex".to_string();
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "UnknownService".to_string();
        manifest.service_bundle = "UnknownService".to_string();
        apex.service_bundle_manifest.push(manifest);
        vsidl_entry.apex.push(apex);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = ServiceBundleManifestReferenceValid::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should have found error
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "references an unknown service bundle 'UnknownService'"
        ));
        assert!(check.is_err());
    }

    #[test]
    fn test_manifest_reference_valid_ok() {
        // GIVEN a catalog with a manifest referencing a valid service bundle
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut apex = Apex::new();
        apex.name = "my_apex".to_string();
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "MyService".to_string();
        manifest.service_bundle = "MyService".to_string();
        apex.service_bundle_manifest.push(manifest);
        vsidl_entry.apex.push(apex);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = ServiceBundleManifestReferenceValid::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should be ok
        assert!(check.is_ok());
    }
}
