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
use vsidl_v1_common::visitors::visitor::VsidlVisitor;
use vsidl_v1_symbols::specific_symbols::service_bundle_manifest_symbol::ServiceBundleManifestSymbol;
use vsidl_v1_symbols::symbol::SymbolKind;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Default)]
pub struct ManifestPackageMatch {
    finding_collector: FindingCollector,
}

impl_context_condition_symtab!(ManifestPackageMatch);
impl VsidlVisitor for ManifestPackageMatch {}

impl SymbolTableChecker for ManifestPackageMatch {
    fn check_apex_service_bundle(
        &mut self,
        symbol_table: &SymbolTable,
        manifest: &ServiceBundleManifestSymbol,
    ) {
        let bundle_name = &manifest.name;
        let enclosing_scope_id = &manifest.symbol.enclosing_scope;

        // 1. Get APEX FQN
        let apex_fqn = manifest.owning_apex(symbol_table).full_name(symbol_table);

        // 2. Resolve the service bundle
        let resolved_bundles: Vec<_> = symbol_table
            .resolve(enclosing_scope_id, bundle_name, false)
            .into_iter()
            .filter(|symbol| matches!(symbol, SymbolKind::ServiceBundle(_)))
            .collect();

        if !resolved_bundles.is_empty() {
            let bundle = match &resolved_bundles[0] {
                SymbolKind::ServiceBundle(b) => b,
                _ => unreachable!(),
            };
            let bundle_package = bundle.package(symbol_table);

            // 3. Compare Service Bundle Package with APEX FQN
            if bundle_package != apex_fqn {
                self.finding_collector.error(
                    FindingId::ManifestPackageMatch,
                    format!(
                        "Service bundle '{}' in APEX '{}' must be in package '{}', but is in package '{}'",
                        bundle.full_name(symbol_table),
                        apex_fqn,
                        apex_fqn,
                        bundle_package
                    ),
                    Some(format!("Must be in package '{}'", apex_fqn)),
                    vec![manifest.name_span.clone().into_option()],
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
    use vsidl_v1::syntax::apex::ServiceBundleManifest;
    use vsidl_v1::syntax::Apex;
    use vsidl_v1::syntax::ServiceBundle;
    use vsidl_v1::syntax::VsidlEntry;
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;

    #[test]
    fn test_manifest_package_mismatch_error() {
        // GIVEN a catalog where service bundle package does not match APEX FQN
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.sdv.oem".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        // Package of bundle will be "com.sdv.oem"
        vsidl_entry.service_bundle.push(bundle);

        let mut apex = Apex::new();
        apex.name = "myapex".to_string(); // FQN: "com.sdv.oem.myapex"
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "MyService".to_string();
        apex.service_bundle.push(manifest);
        vsidl_entry.apex.push(apex);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = ManifestPackageMatch::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should have found error
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "must be in package 'com.sdv.oem.myapex', but is in package 'com.sdv.oem'"
        ));
    }

    #[test]
    fn test_manifest_package_match_ok() {
        // GIVEN a catalog where service bundle package matches APEX FQN
        let mut catalog = Catalog::new();

        let mut vsidl_entry1 = VsidlEntry::new();
        vsidl_entry1.package = "com.sdv.oem.myapex".to_string();
        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry1.service_bundle.push(bundle);
        catalog.catalog_vsidl_files.push((PathBuf::from("file1.vsidl"), vsidl_entry1));

        let mut vsidl_entry2 = VsidlEntry::new();
        vsidl_entry2.package = "com.sdv.oem".to_string();
        let mut apex = Apex::new();
        apex.name = "myapex".to_string(); // FQN: "com.sdv.oem.myapex"
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "com.sdv.oem.myapex.MyService".to_string();
        apex.service_bundle.push(manifest);
        vsidl_entry2.apex.push(apex);
        catalog.catalog_vsidl_files.push((PathBuf::from("file2.vsidl"), vsidl_entry2));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = ManifestPackageMatch::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should be ok
        assert!(check.is_ok());
    }
}
