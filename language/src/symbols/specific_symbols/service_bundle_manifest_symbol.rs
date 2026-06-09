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

use super::apex_symbol::ApexSymbol;
use super::service_bundle_symbol::ServiceBundleSymbol;
use crate::{
    SymbolCommon, SymbolId, SymbolTable, implement_ast_node_deref, implement_symbol_deref,
};
use serde::{Deserialize, Serialize};
use vsidl_v1::span::Span;
use vsidl_v1::syntax::apex::ServiceBundleManifest;

/// Symbol representing a Service Bundle Manifest within an APEX.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct ServiceBundleManifestSymbol {
    /// The original VSIDL AST node ([Apex::ServiceBundleManifest]) this symbol was created from.
    #[serde(
        serialize_with = "vsidl_v1_common::serde_utils::serialize_proto",
        deserialize_with = "vsidl_v1_common::serde_utils::deserialize_proto"
    )]
    pub ast_node: ServiceBundleManifest,
    /// Common information shared across all symbol types (like ID, name, scope).
    pub symbol: SymbolCommon,
    /// The symbol ID of the service bundle this manifest refers to.
    pub(crate) service_bundle: Option<SymbolId>,
    /// Symbol ID of the [ApexSymbol] that owns this manifest.
    pub(crate) owning_apex: Option<SymbolId>,
}

implement_ast_node_deref!(ServiceBundleManifestSymbol, ServiceBundleManifest);

impl ServiceBundleManifestSymbol {
    implement_symbol_deref!();

    /// Returns the service bundle this manifest refers to.
    pub fn service_bundle<'a>(
        &self,
        symbol_table: &'a SymbolTable,
    ) -> Option<&'a ServiceBundleSymbol> {
        symbol_table.panic_if_not_linked();
        self.service_bundle.as_ref().map(|id| symbol_table.get_service_bundle_symbol(id).unwrap())
    }

    /// Returns the APEX that owns this manifest.
    pub fn owning_apex<'a>(&self, symbol_table: &'a SymbolTable) -> &'a ApexSymbol {
        symbol_table.get_apex_symbol(&self.owning_apex.clone().unwrap()).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use crate::SymbolTable;
    use crate::symbol_table_creator::SymbolTableCreator;
    use crate::symbol_table_linker::SymbolTableLinker;
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;

    fn setup_test() -> SymbolTable {
        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push(vsidl_v1_test_data::VSIDL_SYSTEM_GRAPH_VALID.clone());
        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();
        linker.symbol_table().clone()
    }

    #[test]
    fn test_service_bundle() {
        // GIVEN a valid symbol table with an APEX and its manifests
        let symbol_table = setup_test();
        let apex_symbol = symbol_table.resolve_apex_fqn("sdv.test.MyApex")[0].clone();
        let manifest_symbol = apex_symbol.service_bundle_manifests(&symbol_table)[0];

        // WHEN getting its service bundle
        let bundle = manifest_symbol.service_bundle(&symbol_table);

        // THEN the service bundle should be found
        assert!(bundle.is_some());
        assert_eq!(bundle.unwrap().name(), "ServiceBundleOne");
    }

    #[test]
    fn test_owning_apex() {
        // GIVEN a valid symbol table with an APEX and its manifests
        let symbol_table = setup_test();
        let apex_symbol = symbol_table.resolve_apex_fqn("sdv.test.MyApex")[0].clone();
        let manifest_symbol = apex_symbol.service_bundle_manifests(&symbol_table)[0];

        // WHEN getting its apex
        let apex = manifest_symbol.owning_apex(&symbol_table);

        // THEN the apex should be found
        assert_eq!(apex.name(), "MyApex");
    }
}
