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
use super::service_bundle_instance_symbol::ServiceBundleInstanceSymbol;
use crate::{
    SymbolCommon, SymbolId, SymbolTable, implement_ast_node_deref, implement_symbol_deref,
};
use serde::{Deserialize, Serialize};
use vsidl_v1::span::Span;

/// Symbol representing a VM within a Host.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct VmSymbol {
    /// The original VSIDL AST node ([Host::Vm]) this symbol was created from.
    #[serde(
        serialize_with = "vsidl_v1_common::serde_utils::serialize_proto",
        deserialize_with = "vsidl_v1_common::serde_utils::deserialize_proto"
    )]
    pub ast_node: vsidl_v1::syntax::host::Vm,
    /// Common information shared across all symbol types (like ID, name, scope).
    pub symbol: SymbolCommon,
    /// Symbol IDs of the [ServiceBundleInstanceSymbol]s defined within this VM.
    pub(crate) service_bundle_instances: Vec<SymbolId>,
    /// Symbol IDs of the [GroupSymbol]s defined within this VM.
    pub(crate) groups: Vec<SymbolId>,
}

implement_ast_node_deref!(VmSymbol, vsidl_v1::syntax::host::Vm);

impl VmSymbol {
    implement_symbol_deref!();

    /// Returns the [ServiceBundleInstanceSymbol]s defined within this VM.
    pub fn service_bundle_instances<'a>(
        &self,
        symbol_table: &'a SymbolTable,
    ) -> Vec<&'a ServiceBundleInstanceSymbol> {
        self.service_bundle_instances
            .iter()
            .map(|id| symbol_table.get_service_bundle_instance_symbol(id).unwrap())
            .collect()
    }

    /// Returns the [GroupSymbol]s defined within this VM.
    pub fn groups<'a>(&self, symbol_table: &'a SymbolTable) -> Vec<&'a OrchestrationGroupSymbol> {
        self.groups
            .iter()
            .map(|id| symbol_table.get_orchestration_group_symbol(id).unwrap())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::SymbolTable;
    use crate::symbol_table_creator::SymbolTableCreator;
    use crate::symbol_table_linker::SymbolTableLinker;
    use crate::vm_symbol::VmSymbol;
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;

    fn setup_test(vm_name: &str) -> (SymbolTable, VmSymbol) {
        // Given: A valid catalog
        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push(vsidl_v1_test_data::VSIDL_SYSTEM_GRAPH_VALID.clone());
        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();
        (linker.symbol_table().clone(), linker.symbol_table().resolve_vm_fqn(vm_name)[0].clone())
    }

    #[test]
    fn test_service_bundle_instances() {
        // GIVEN a valid symbol table with a VM
        let (symbol_table, vm_symbol) = setup_test("sdv.test.MyHost.MyVM");

        // WHEN getting the service bundle instances
        let instances = vm_symbol.service_bundle_instances(&symbol_table);

        // THEN the instance should be found
        assert_eq!(instances.len(), 1);
        assert_eq!(instances[0].name(), "inst1");
    }
}
