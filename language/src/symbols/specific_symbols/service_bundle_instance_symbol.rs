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

use super::orchestration_group_symbol::OrchestrationGroupSymbol;
use super::service_bundle_manifest_symbol::ServiceBundleManifestSymbol;
use super::service_bundle_symbol::ServiceBundleSymbol;
use super::vm_symbol::VmSymbol;
use crate::{
    SymbolCommon, SymbolId, SymbolTable, implement_ast_node_deref, implement_symbol_deref,
};
use serde::{Deserialize, Serialize};
use vsidl_v1::span::Span;

/// Symbol representing a Service Bundle Instance.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct ServiceBundleInstanceSymbol {
    /// The original VSIDL AST node ([Host::Vm::ServiceBundleInstance]) this symbol was created from.
    #[serde(
        serialize_with = "vsidl_v1_common::serde_utils::serialize_proto",
        deserialize_with = "vsidl_v1_common::serde_utils::deserialize_proto"
    )]
    pub ast_node: vsidl_v1::syntax::host::vm::ServiceBundleInstance,
    /// Common information shared across all symbol types (like ID, name, scope).
    pub symbol: SymbolCommon,
    /// The symbol ID of the service bundle manifest this instance refers to.
    pub(crate) manifest: Option<SymbolId>,
    /// Symbol IDs of the groups this instance belongs to.
    pub(crate) groups: Vec<SymbolId>,
    /// Symbol ID of the [VmSymbol] that owns this instance.
    pub(crate) owning_vm: Option<SymbolId>,
}

implement_ast_node_deref!(
    ServiceBundleInstanceSymbol,
    vsidl_v1::syntax::host::vm::ServiceBundleInstance
);

impl ServiceBundleInstanceSymbol {
    implement_symbol_deref!();

    /// Returns the service bundle manifest this instance refers to.
    pub fn manifest<'a>(
        &self,
        symbol_table: &'a SymbolTable,
    ) -> Option<&'a ServiceBundleManifestSymbol> {
        symbol_table.panic_if_not_linked();
        self.manifest
            .as_ref()
            .map(|id| symbol_table.get_service_bundle_manifest_symbol(id).unwrap())
    }

    /// Returns the service bundle this instance refers to.
    pub fn service_bundle<'a>(
        &self,
        symbol_table: &'a SymbolTable,
    ) -> Option<&'a ServiceBundleSymbol> {
        self.manifest(symbol_table).and_then(|m| m.service_bundle(symbol_table))
    }

    /// Returns the groups this instance belongs to.
    pub fn groups<'a>(&self, symbol_table: &'a SymbolTable) -> Vec<&'a OrchestrationGroupSymbol> {
        symbol_table.panic_if_not_linked();
        self.groups
            .iter()
            .map(|id| symbol_table.get_orchestration_group_symbol(id).unwrap())
            .collect()
    }

    /// Returns the VM that owns this service bundle instance.
    pub fn owning_vm<'a>(&self, symbol_table: &'a SymbolTable) -> &'a VmSymbol {
        symbol_table.get_vm_symbol(&self.owning_vm.clone().unwrap()).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use crate::SymbolTable;
    use crate::service_bundle_instance_symbol::ServiceBundleInstanceSymbol;
    use crate::symbol_table_creator::SymbolTableCreator;
    use crate::symbol_table_linker::SymbolTableLinker;
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;

    fn setup_test() -> (SymbolTable, ServiceBundleInstanceSymbol) {
        // Given: A valid catalog
        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push(vsidl_v1_test_data::VSIDL_SYSTEM_GRAPH_VALID.clone());
        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();
        let symbol_table = linker.symbol_table().clone();
        let instance_symbol = symbol_table
            .get_all_service_bundle_instance_symbols()
            .into_iter()
            .find(|s| s.name() == "inst1")
            .cloned()
            .unwrap();
        (symbol_table, instance_symbol)
    }

    #[test]
    fn test_service_bundle() {
        // GIVEN a valid symbol table with a service bundle instance
        let (symbol_table, instance_symbol) = setup_test();

        // WHEN getting the service bundle
        let bundle = instance_symbol.service_bundle(&symbol_table);

        // THEN the service bundle should be found
        assert!(bundle.is_some());
        assert_eq!(bundle.unwrap().name(), "ServiceBundleOne");
    }

    #[test]
    fn test_owning_vm() {
        // GIVEN a valid symbol table with a service bundle instance
        let (symbol_table, instance_symbol) = setup_test();

        // WHEN getting the owning VM
        let vm = instance_symbol.owning_vm(&symbol_table);

        // THEN the VM should be found
        assert_eq!(vm.name(), "MyVM");
    }
}
