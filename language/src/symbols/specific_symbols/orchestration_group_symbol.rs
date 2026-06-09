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

use super::service_bundle_instance_symbol::ServiceBundleInstanceSymbol;
use super::vm_symbol::VmSymbol;
use crate::{
    SymbolCommon, SymbolId, SymbolTable, implement_ast_node_deref, implement_symbol_deref,
};
use serde::{Deserialize, Serialize};
use vsidl_v1::span::Span;
use vsidl_v1::syntax::host::vm::orchestration::OrchestrationGroup;

/// Symbol representing a Group of service bundle instances.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct OrchestrationGroupSymbol {
    /// The original VSIDL AST node ([Host::Vm::Orchestration::Group]) this symbol was created from.
    #[serde(
        serialize_with = "vsidl_v1_common::serde_utils::serialize_proto",
        deserialize_with = "vsidl_v1_common::serde_utils::deserialize_proto"
    )]
    pub ast_node: OrchestrationGroup,
    /// Common information shared across all symbol types (like ID, name, scope).
    pub symbol: SymbolCommon,
    /// Symbol IDs of the groups this group belongs to.
    pub(crate) supergroups: Vec<SymbolId>,
    /// Symbol IDs of the groups contained by this group.
    pub(crate) subgroups: Vec<SymbolId>,
    /// Symbol IDs of the service bundle instances belonging to this group.
    pub(crate) instances: Vec<SymbolId>,
    /// Symbol ID of the [VmSymbol] that owns this group.
    pub(crate) owning_vm: Option<SymbolId>,
}

implement_ast_node_deref!(OrchestrationGroupSymbol, OrchestrationGroup);

impl OrchestrationGroupSymbol {
    implement_symbol_deref!();

    /// Returns the service bundle instances belonging to this group.
    pub fn instances<'a>(
        &self,
        symbol_table: &'a SymbolTable,
    ) -> Vec<&'a ServiceBundleInstanceSymbol> {
        symbol_table.panic_if_not_linked();
        self.instances
            .iter()
            .map(|id| symbol_table.get_service_bundle_instance_symbol(id).unwrap())
            .collect()
    }

    /// Returns the subgroups belonging to this group.
    pub fn subgroups<'a>(
        &self,
        symbol_table: &'a SymbolTable,
    ) -> Vec<&'a OrchestrationGroupSymbol> {
        symbol_table.panic_if_not_linked();
        self.subgroups
            .iter()
            .map(|id| symbol_table.get_orchestration_group_symbol(id).unwrap())
            .collect()
    }

    /// Returns the parent groups this group belongs to.
    pub fn supergroups<'a>(
        &self,
        symbol_table: &'a SymbolTable,
    ) -> Vec<&'a OrchestrationGroupSymbol> {
        symbol_table.panic_if_not_linked();
        self.supergroups
            .iter()
            .map(|id| symbol_table.get_orchestration_group_symbol(id).unwrap())
            .collect()
    }

    /// Returns the VM that owns this orchestration group.
    pub fn owning_vm<'a>(&self, symbol_table: &'a SymbolTable) -> &'a VmSymbol {
        symbol_table.get_vm_symbol(&self.owning_vm.clone().unwrap()).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use crate::SymbolTable;
    use crate::orchestration_group_symbol::OrchestrationGroupSymbol;
    use crate::symbol_table_creator::SymbolTableCreator;
    use crate::symbol_table_linker::SymbolTableLinker;
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;

    fn setup_test(group_name: &str) -> (SymbolTable, OrchestrationGroupSymbol) {
        // Given: A valid catalog
        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push(vsidl_v1_test_data::VSIDL_ALL_AST_NODE_TYPES.clone());
        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();
        let symbol_table = linker.symbol_table().clone();
        let group_symbol = symbol_table.resolve_group_fqn(group_name)[0].clone();
        (symbol_table, group_symbol)
    }

    #[test]
    fn test_instances() {
        // GIVEN a valid symbol table with a group
        let (symbol_table, group_symbol) =
            setup_test("sdv.test.TireMonitoringSystem.ZoneController.CriticalInstances");

        // WHEN getting the instances
        let instances = group_symbol.instances(&symbol_table);

        // THEN the instance should be found
        assert_eq!(instances.len(), 3);
        assert_eq!(instances[0].name(), "tpms_driver");
        assert_eq!(instances[1].name(), "tpms_driver2");
        assert_eq!(instances[2].name(), "tpms_driver3");
    }

    #[test]
    fn test_subgroups() {
        // GIVEN a valid symbol table with a group
        let (symbol_table, group_symbol) =
            setup_test("sdv.test.TireMonitoringSystem.ZoneController.AllInstances");

        // WHEN getting the subgroups
        let subgroups = group_symbol.subgroups(&symbol_table);

        // THEN the subgroup should be found
        assert_eq!(subgroups.len(), 1);
        assert_eq!(subgroups[0].name(), "CriticalInstances");
    }

    #[test]
    fn test_supergroups() {
        // GIVEN a valid symbol table with a group
        let (symbol_table, group_symbol) =
            setup_test("sdv.test.TireMonitoringSystem.ZoneController.CriticalInstances");

        // WHEN getting the parent groups
        let parents = group_symbol.supergroups(&symbol_table);

        // THEN the parent groups should be found
        assert_eq!(parents.len(), 1);
        assert_eq!(parents[0].name(), "AllInstances");
    }

    #[test]
    fn test_owning_vm() {
        // GIVEN a valid symbol table with a group
        let (symbol_table, group_symbol) =
            setup_test("sdv.test.TireMonitoringSystem.ZoneController.CriticalInstances");

        // WHEN getting the VM
        let vm = group_symbol.owning_vm(&symbol_table);

        // THEN the vm should be found
        assert_eq!(vm.name(), "ZoneController");
    }
}
