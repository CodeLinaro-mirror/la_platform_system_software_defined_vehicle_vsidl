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
use vsidl_v1_symbols::specific_symbols::apex_symbol::ApexSymbol;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Default)]
pub struct ApexNameUnique {
    finding_collector: FindingCollector,
}

impl_context_condition_symtab!(ApexNameUnique);
impl VsidlVisitor for ApexNameUnique {}

impl SymbolTableChecker for ApexNameUnique {
    fn check_apex(&mut self, symbol_table: &SymbolTable, apex: &ApexSymbol) {
        let fqn = apex.full_name(symbol_table);
        let apexes = symbol_table.resolve_apex_fqn(fqn.clone());

        if apexes.len() > 1 {
            self.finding_collector.error(
                FindingId::ApexFqnDuplicate,
                format!("There are multiple APEXes with the fully-qualified name '{}'", fqn),
                None,
                vec![apex.name_span.clone().into_option()],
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
    use vsidl_v1::syntax::VsidlEntry;
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;

    #[test]
    fn test_apex_fqn_duplicate_error() {
        // GIVEN a catalog with two APEXes with same FQN
        let mut catalog = Catalog::new();

        let mut vsidl_entry1 = VsidlEntry::new();
        vsidl_entry1.package = "com.google.sdv".to_string();
        let mut apex1 = Apex::new();
        apex1.name = "sample".to_string();
        vsidl_entry1.apex.push(apex1);
        catalog.catalog_vsidl_files.push((PathBuf::from("file1.vsidl"), vsidl_entry1));

        let mut vsidl_entry2 = VsidlEntry::new();
        vsidl_entry2.package = "com.google.sdv".to_string();
        let mut apex2 = Apex::new();
        apex2.name = "sample".to_string();
        vsidl_entry2.apex.push(apex2);
        catalog.catalog_vsidl_files.push((PathBuf::from("file2.vsidl"), vsidl_entry2));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = ApexNameUnique::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should have found error
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "There are multiple APEXes with the fully-qualified name 'com.google.sdv.sample'"
        ));
        assert!(check.is_err());
    }

    #[test]
    fn test_apex_fqn_unique_ok() {
        // GIVEN a catalog with unique APEX FQNs
        let mut catalog = Catalog::new();

        let mut vsidl_entry1 = VsidlEntry::new();
        vsidl_entry1.package = "com.google.sdv".to_string();
        let mut apex1 = Apex::new();
        apex1.name = "sample1".to_string();
        vsidl_entry1.apex.push(apex1);
        catalog.catalog_vsidl_files.push((PathBuf::from("file1.vsidl"), vsidl_entry1));

        let mut vsidl_entry2 = VsidlEntry::new();
        vsidl_entry2.package = "com.google.sdv".to_string();
        let mut apex2 = Apex::new();
        apex2.name = "sample2".to_string();
        vsidl_entry2.apex.push(apex2);
        catalog.catalog_vsidl_files.push((PathBuf::from("file2.vsidl"), vsidl_entry2));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = ApexNameUnique::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should be ok
        assert!(check.is_ok());
    }
}
