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

use super::vm_symbol::VmSymbol;
use crate::{
    SymbolCommon, SymbolId, SymbolTable, implement_ast_node_deref, implement_symbol_deref,
};
use serde::{Deserialize, Serialize};
use vsidl_v1::span::Span;
use vsidl_v1::syntax::Host;

/// Symbol representing a VSIDL Host (runtime architecture).
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct HostSymbol {
    /// The original VSIDL AST node ([Host]) this symbol was created from.
    #[serde(
        serialize_with = "vsidl_v1_common::serde_utils::serialize_proto",
        deserialize_with = "vsidl_v1_common::serde_utils::deserialize_proto"
    )]
    pub ast_node: Host,
    /// Common information shared across all symbol types (like ID, name, scope).
    pub symbol: SymbolCommon,
    /// Symbol IDs of the [VmSymbol]s defined within this host.
    pub(crate) vms: Vec<SymbolId>,
}

implement_ast_node_deref!(HostSymbol, Host);

impl HostSymbol {
    implement_symbol_deref!();

    /// Returns the [VmSymbol]s defined within this host.
    pub fn vms<'a>(&self, symbol_table: &'a SymbolTable) -> Vec<&'a VmSymbol> {
        self.vms.iter().map(|id| symbol_table.get_vm_symbol(id).unwrap()).collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::SymbolTable;
    use crate::host_symbol::HostSymbol;
    use crate::symbol_table_creator::SymbolTableCreator;
    use crate::symbol_table_linker::SymbolTableLinker;
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;

    fn setup_test(host_name: &str) -> (SymbolTable, HostSymbol) {
        // Given: A valid catalog
        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push(vsidl_v1_test_data::VSIDL_SYSTEM_GRAPH_VALID.clone());
        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();
        (
            linker.symbol_table().clone(),
            linker.symbol_table().resolve_host_fqn(host_name)[0].clone(),
        )
    }

    #[test]
    fn test_vms() {
        // GIVEN a valid symbol table with a host
        let (symbol_table, host_symbol) = setup_test("sdv.test.MyHost");

        // WHEN getting the VMs
        let vms = host_symbol.vms(&symbol_table);

        // THEN the VM should be found
        assert_eq!(vms.len(), 1);
        assert_eq!(vms[0].name, "MyVM");
    }
}
