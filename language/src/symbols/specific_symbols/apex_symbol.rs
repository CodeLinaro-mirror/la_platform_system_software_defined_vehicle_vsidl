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

use super::service_bundle_manifest_symbol::ServiceBundleManifestSymbol;
use crate::{
    SymbolCommon, SymbolId, SymbolTable, implement_ast_node_deref, implement_symbol_deref,
};
use serde::{Deserialize, Serialize};
use vsidl_v1::span::Span;
use vsidl_v1::syntax::Apex;

/// Symbol representing a VSIDL APEX build rule.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct ApexSymbol {
    /// The original VSIDL AST node ([Apex]) this symbol was created from.
    #[serde(
        serialize_with = "vsidl_v1_common::serde_utils::serialize_proto",
        deserialize_with = "vsidl_v1_common::serde_utils::deserialize_proto"
    )]
    pub ast_node: Apex,
    /// Common information shared across all symbol types (like ID, name, scope).
    pub symbol: SymbolCommon,
    /// Symbol IDs of the [ServiceBundleManifestSymbol]s defined within this APEX.
    pub(crate) service_bundle_manifests: Vec<SymbolId>,
}

implement_ast_node_deref!(ApexSymbol, Apex);

impl ApexSymbol {
    implement_symbol_deref!();

    /// Returns the [ServiceBundleManifestSymbol]s defined within this APEX.
    pub fn service_bundle_manifests<'a>(
        &self,
        symbol_table: &'a SymbolTable,
    ) -> Vec<&'a ServiceBundleManifestSymbol> {
        self.service_bundle_manifests
            .iter()
            .map(|id| symbol_table.get_service_bundle_manifest_symbol(id).unwrap())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::SymbolTable;
    use crate::apex_symbol::ApexSymbol;
    use crate::symbol_table_creator::SymbolTableCreator;
    use crate::symbol_table_linker::SymbolTableLinker;
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;

    fn setup_test(apex_name: &str) -> (SymbolTable, ApexSymbol) {
        // Given: A valid catalog
        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push(vsidl_v1_test_data::VSIDL_SYSTEM_GRAPH_VALID.clone());
        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();
        let symbol_table = linker.symbol_table().clone();
        let apex_symbol = symbol_table.resolve_apex_fqn(apex_name)[0].clone();
        (symbol_table, apex_symbol)
    }

    #[test]
    fn test_service_bundle_manifests() {
        // GIVEN a valid symbol table with an APEX
        let (symbol_table, apex_symbol) = setup_test("sdv.test.MyApex");

        // WHEN getting the service bundle manifests
        let manifests = apex_symbol.service_bundle_manifests(&symbol_table);

        // THEN the manifest should be found
        assert_eq!(manifests.len(), 1);
        assert_eq!(manifests[0].name(), "ServiceBundleOne");
    }
}
