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
use vsidl_v1_symbols::SymbolKind;
use vsidl_v1_symbols::specific_symbols::apex_symbol::ApexSymbol;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Default)]
pub struct OneManifestPerBundle {
    finding_collector: FindingCollector,
}

impl_context_condition_symtab!(OneManifestPerBundle);
impl VsidlVisitor for OneManifestPerBundle {}

impl SymbolTableChecker for OneManifestPerBundle {
    fn check_apex(&mut self, symbol_table: &SymbolTable, apex: &ApexSymbol) {
        let mut bundle_to_manifests: HashMap<String, Vec<Option<Span>>> = HashMap::new();

        for manifest in apex.service_bundle_manifests(symbol_table) {
            let bundle_name = &manifest.ast_node.service_bundle;
            let enclosing_scope_id = &manifest.symbol.enclosing_scope;

            // Resolve the service bundle name to get its FQN
            let resolved_bundles: Vec<_> = symbol_table
                .resolve(enclosing_scope_id, bundle_name, false)
                .into_iter()
                .filter(|symbol| matches!(symbol, SymbolKind::ServiceBundle(_)))
                .collect();

            if !resolved_bundles.is_empty() {
                let bundle_fqn = resolved_bundles[0].full_name(symbol_table);
                bundle_to_manifests
                    .entry(bundle_fqn)
                    .or_default()
                    .push(manifest.service_bundle_span.clone().into_option());
            }
        }

        for (bundle_fqn, manifest_spans) in bundle_to_manifests {
            if manifest_spans.len() > 1 {
                let apex_fqn = apex.full_name(symbol_table);

                self.finding_collector.error(
                    FindingId::OneManifestPerBundle,
                    format!(
                        "Service bundle '{}' is configured multiple times in APEX '{}'",
                        bundle_fqn, apex_fqn,
                    ),
                    Some("Configured multiple times in the same APEX".to_string()),
                    manifest_spans,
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
    use vsidl_v1::syntax::Apex;
    use vsidl_v1::syntax::ServiceBundle;
    use vsidl_v1::syntax::VsidlEntry;
    use vsidl_v1::syntax::apex::ServiceBundleManifest;
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;
    use vsidl_v1_symbols::symbol_table_linker::SymbolTableLinker;

    fn check(catalog: Catalog) -> OneManifestPerBundle {
        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut check = OneManifestPerBundle::default();
        check.check_linked_symbol_table(linker.symbol_table());
        check
    }

    #[test]
    fn test_multiple_manifests_for_same_bundle_in_same_apex_error() {
        // GIVEN a catalog with one APEX referencing the same service bundle twice
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut apex = Apex::new();
        apex.name = "my_apex".to_string();

        let mut manifest1 = ServiceBundleManifest::new();
        manifest1.name = "MyService".to_string();
        manifest1.service_bundle = ".com.google.sdv.MyService".to_string();
        apex.service_bundle_manifest.push(manifest1);

        let mut manifest2 = ServiceBundleManifest::new();
        manifest2.name = "MyService".to_string();
        manifest2.service_bundle = ".com.google.sdv.MyService".to_string();
        apex.service_bundle_manifest.push(manifest2);

        vsidl_entry.apex.push(apex);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        // WHEN executing context condition
        let mut check = check(catalog);

        // THEN should have found error
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "Service bundle 'com.google.sdv.MyService' is configured multiple times in APEX 'com.google.sdv.my_apex'"
        ));
    }

    #[test]
    fn test_same_bundle_in_different_apexes_ok() {
        // GIVEN a catalog with two APEXes referencing the same service bundle
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut apex1 = Apex::new();
        apex1.name = "apex1".to_string();
        let mut manifest1 = ServiceBundleManifest::new();
        manifest1.name = "MyService".to_string();
        manifest1.service_bundle = ".com.google.sdv.MyService".to_string();
        apex1.service_bundle_manifest.push(manifest1);
        vsidl_entry.apex.push(apex1);

        let mut apex2 = Apex::new();
        apex2.name = "apex2".to_string();
        let mut manifest2 = ServiceBundleManifest::new();
        manifest2.name = "MyService".to_string();
        manifest2.service_bundle = ".com.google.sdv.MyService".to_string();
        apex2.service_bundle_manifest.push(manifest2);
        vsidl_entry.apex.push(apex2);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        // WHEN executing context condition
        let mut check = check(catalog);

        // THEN should be ok
        assert!(check.is_ok());
    }

    #[test]
    fn test_single_manifest_per_bundle_ok() {
        // GIVEN a catalog with one manifest per service bundle
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut bundle1 = ServiceBundle::new();
        bundle1.name = "Service1".to_string();
        vsidl_entry.service_bundle.push(bundle1);

        let mut bundle2 = ServiceBundle::new();
        bundle2.name = "Service2".to_string();
        vsidl_entry.service_bundle.push(bundle2);

        let mut apex = Apex::new();
        apex.name = "my_apex".to_string();

        let mut manifest1 = ServiceBundleManifest::new();
        manifest1.name = "Service1".to_string();
        manifest1.service_bundle = ".com.google.sdv.Service1".to_string();
        apex.service_bundle_manifest.push(manifest1);

        let mut manifest2 = ServiceBundleManifest::new();
        manifest2.name = "Service2".to_string();
        manifest2.service_bundle = ".com.google.sdv.Service2".to_string();
        apex.service_bundle_manifest.push(manifest2);

        vsidl_entry.apex.push(apex);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        // WHEN executing context condition
        let mut check = check(catalog);

        // THEN should be ok
        assert!(check.is_ok());
    }
}
