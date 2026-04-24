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
use vsidl_v1_symbols::specific_symbols::host_symbol::HostSymbol;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Default)]
pub struct HostNameUnique {
    finding_collector: FindingCollector,
    // Maps host name to its spans
    seen_host_names: HashMap<String, Vec<Option<Span>>>,
}

impl_context_condition_symtab!(HostNameUnique);
impl VsidlVisitor for HostNameUnique {}

impl SymbolTableChecker for HostNameUnique {
    fn check_host(&mut self, _symbol_table: &SymbolTable, host: &HostSymbol) {
        self.seen_host_names
            .entry(host.name.clone())
            .or_default()
            .push(host.name_span.clone().into_option());
    }

    fn after_checks(&mut self, _symbol_table: &SymbolTable) {
        for (name, spans) in &self.seen_host_names {
            if spans.len() > 1 {
                self.finding_collector.error(
                    FindingId::HostNameUnique,
                    format!(
                        "Host name '{}' is used multiple times. Host names must be unique.",
                        name
                    ),
                    Some("Duplicate host name".to_string()),
                    spans.clone(),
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
    use vsidl_v1::syntax::Host;
    use vsidl_v1::syntax::VsidlEntry;
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;

    #[test]
    fn test_host_name_duplicate_error() {
        // GIVEN a catalog with two hosts with same name
        let mut catalog = Catalog::new();

        let mut vsidl_entry1 = VsidlEntry::new();
        vsidl_entry1.package = "com.google.sdv".to_string();
        let mut host1 = Host::new();
        host1.name = "physical-host-1".to_string();
        vsidl_entry1.host.push(host1);
        catalog.catalog_vsidl_files.push((PathBuf::from("file1.vsidl"), vsidl_entry1));

        let mut vsidl_entry2 = VsidlEntry::new();
        vsidl_entry2.package = "com.google.sdv".to_string();
        let mut host2 = Host::new();
        host2.name = "physical-host-1".to_string();
        vsidl_entry2.host.push(host2);
        catalog.catalog_vsidl_files.push((PathBuf::from("file2.vsidl"), vsidl_entry2));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = HostNameUnique::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should have found error
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "Host name 'physical-host-1' is used multiple times"
        ));
    }

    #[test]
    fn test_host_name_duplicate_different_packages_error() {
        // GIVEN a catalog with two hosts with same name in DIFFERENT packages
        let mut catalog = Catalog::new();

        let mut vsidl_entry1 = VsidlEntry::new();
        vsidl_entry1.package = "com.google.sdv.pkg1".to_string();
        let mut host1 = Host::new();
        host1.name = "shared-host-name".to_string();
        vsidl_entry1.host.push(host1);
        catalog.catalog_vsidl_files.push((PathBuf::from("file1.vsidl"), vsidl_entry1));

        let mut vsidl_entry2 = VsidlEntry::new();
        vsidl_entry2.package = "com.google.sdv.pkg2".to_string();
        let mut host2 = Host::new();
        host2.name = "shared-host-name".to_string();
        vsidl_entry2.host.push(host2);
        catalog.catalog_vsidl_files.push((PathBuf::from("file2.vsidl"), vsidl_entry2));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = HostNameUnique::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should have found error (global uniqueness)
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "Host name 'shared-host-name' is used multiple times"
        ));
    }

    #[test]
    fn test_host_name_unique_ok() {
        // GIVEN a catalog with unique host names
        let mut catalog = Catalog::new();

        let mut vsidl_entry1 = VsidlEntry::new();
        vsidl_entry1.package = "com.google.sdv".to_string();
        let mut host1 = Host::new();
        host1.name = "host-1".to_string();
        vsidl_entry1.host.push(host1);
        catalog.catalog_vsidl_files.push((PathBuf::from("file1.vsidl"), vsidl_entry1));

        let mut vsidl_entry2 = VsidlEntry::new();
        vsidl_entry2.package = "com.google.sdv".to_string();
        let mut host2 = Host::new();
        host2.name = "host-2".to_string();
        vsidl_entry2.host.push(host2);
        catalog.catalog_vsidl_files.push((PathBuf::from("file2.vsidl"), vsidl_entry2));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = HostNameUnique::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should be ok
        assert!(check.is_ok());
    }
}
