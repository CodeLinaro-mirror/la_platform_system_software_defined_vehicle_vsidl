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
use vsidl_v1_symbols::service_bundle_symbol::ServiceBundleSource;
use vsidl_v1_symbols::specific_symbols::service_bundle_symbol::ServiceBundleSymbol;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Default)]
pub struct ServiceBundleInApex {
    finding_collector: FindingCollector,
    check_disabled: bool,
}

impl_context_condition_symtab!(ServiceBundleInApex);
impl VsidlVisitor for ServiceBundleInApex {}

impl SymbolTableChecker for ServiceBundleInApex {
    fn before_checks(&mut self, symbol_table: &SymbolTable) {
        // To avoid printing warnings for catalogs that don't use the system graph,
        // this check is only enabled if there is at least one `apex` block
        self.check_disabled = symbol_table.get_all_apex_symbols().is_empty();
    }

    fn check_service_bundle(&mut self, symbol_table: &SymbolTable, bundle: &ServiceBundleSymbol) {
        // Skip check if codegen is disabled
        if bundle.build_cfg.skip_codegen.unwrap_or_default() {
            return;
        }

        // Skip check if no `apex` block is present
        if self.check_disabled {
            return;
        }

        // Skip bundles that are not under the control of the current catalog
        // this especially includes SDV agents that are deployed independently
        // of VSIDLC
        if bundle.source == ServiceBundleSource::DEPENDENCY {
            return;
        }

        let bundle_fqn = bundle.full_name(symbol_table);

        // Find if any APEX contains a manifest for this service bundle
        let is_in_apex =
            symbol_table.get_all_service_bundle_manifest_symbols().iter().any(|manifest| {
                if let Some(manifest_bundle) = manifest.service_bundle(symbol_table) {
                    manifest_bundle.id() == bundle.id()
                } else {
                    false
                }
            });

        if !is_in_apex {
            self.finding_collector.warn(
                FindingId::ServiceBundleInApex,
                format!("Service bundle '{}' is not contained in any APEX. It might not be packaged for deployment.", bundle_fqn),
                Some("Service bundle is not contained in any APEX".to_string()),
                vec![bundle.name_span.clone().into_option()],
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
    use vsidl_v1_symbols::symbol_table_linker::SymbolTableLinker;

    #[test]
    fn test_service_bundle_not_in_apex_warning() {
        // GIVEN a catalog with a service bundle and an unrelated APEX
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut apex = Apex::new();
        apex.name = "other_apex".to_string();
        vsidl_entry.apex.push(apex);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        // WHEN executing context condition
        let mut check = ServiceBundleInApex::default();
        check.check_linked_symbol_table(linker.symbol_table());

        // THEN should have found warning
        assert!(check.has_findings());
        assert!(check.any_finding_contains(
            FindingSeverity::Warn,
            "Service bundle 'com.google.sdv.MyService' is not contained in any APEX"
        ));
    }

    #[test]
    fn test_service_bundle_in_apex_ok() {
        // GIVEN a catalog with a service bundle contained in an APEX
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
        manifest.service_bundle = "com.google.sdv.MyService".to_string();
        apex.service_bundle_manifest.push(manifest);
        vsidl_entry.apex.push(apex);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        // WHEN executing context condition
        let mut check = ServiceBundleInApex::default();
        check.check_linked_symbol_table(linker.symbol_table());

        // THEN should be ok
        assert!(check.is_ok());
        assert!(!check.has_findings());
    }

    #[test]
    fn test_service_bundle_skip_codegen_ok() {
        // GIVEN a catalog with a service bundle that skips codegen and is not in an APEX
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        bundle.build_cfg.mut_or_insert_default().skip_codegen = Some(true);
        vsidl_entry.service_bundle.push(bundle);

        let mut apex = Apex::new();
        apex.name = "other_apex".to_string();
        vsidl_entry.apex.push(apex);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        // WHEN executing context condition
        let mut check = ServiceBundleInApex::default();
        check.check_linked_symbol_table(linker.symbol_table());

        // THEN should be ok
        assert!(check.is_ok());
        assert!(!check.has_findings());
    }

    #[test]
    fn test_service_bundle_no_apex_ok() {
        // GIVEN a catalog with a service bundle and NO APEX blocks
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        // WHEN executing context condition
        let mut check = ServiceBundleInApex::default();
        check.check_linked_symbol_table(linker.symbol_table());

        // THEN should not have findings
        assert!(check.is_ok());
        assert!(!check.has_findings());
    }

    #[test]
    fn test_service_bundle_dependency_ok() {
        // GIVEN a catalog with an APEX (to enable the check) and a service bundle
        // that comes from a dependency and is not in an APEX
        let mut catalog = Catalog::new();

        let mut local_vsidl_entry = VsidlEntry::new();
        local_vsidl_entry.package = "com.google.local".to_string();
        let mut apex = Apex::new();
        apex.name = "some_apex".to_string();
        local_vsidl_entry.apex.push(apex);
        catalog.catalog_vsidl_files.push((PathBuf::from("local.vsidl"), local_vsidl_entry));

        let mut dep_vsidl_entry = VsidlEntry::new();
        dep_vsidl_entry.package = "com.google.sdv".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        dep_vsidl_entry.service_bundle.push(bundle);

        catalog.dependencies_vsidl_files.push(dep_vsidl_entry);

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        // WHEN executing context condition
        let mut check = ServiceBundleInApex::default();
        check.check_linked_symbol_table(linker.symbol_table());

        // THEN should be ok and not have findings
        assert!(check.is_ok());
        assert!(!check.has_findings());
    }
}
