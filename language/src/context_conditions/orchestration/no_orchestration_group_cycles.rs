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
use std::collections::HashMap;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;
use vsidl_v1_symbols::specific_symbols::orchestration_group_symbol::OrchestrationGroupSymbol;
use vsidl_v1_symbols::symbol::SymbolId;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NodeState {
    // The node is in the current recursion stack. If you encounter a node in this state, a cycle exists.
    Visiting,
    // The node and all its descendants have been fully processed. It is safe to skip.
    Visited,
}

#[derive(Debug, Default)]
pub struct NoOrchestrationGroupCycles {
    finding_collector: FindingCollector,
    node_states: HashMap<SymbolId, NodeState>,
}

impl_context_condition_symtab!(NoOrchestrationGroupCycles);
impl VsidlVisitor for NoOrchestrationGroupCycles {}

impl NoOrchestrationGroupCycles {
    fn detect_cycle(
        &mut self,
        symbol_table: &SymbolTable,
        current_group: &OrchestrationGroupSymbol,
        path: &mut Vec<String>,
    ) {
        let current_id = current_group.id();

        match self.node_states.get(&current_id) {
            Some(NodeState::Visiting) => {
                // Cycle detected
                self.finding_collector.error(
                    FindingId::NoOrchestrationGroupCycles,
                    format!(
                        "Cycle detected in orchestration group subgroup relationships: {} -> {}",
                        path.join(" -> "),
                        current_group.full_name(symbol_table)
                    ),
                    Some("Circular dependency in subgroup relationships".to_string()),
                    vec![current_group.span.clone().into_option()],
                );
                return;
            }
            Some(NodeState::Visited) => return,
            None => {}
        }

        self.node_states.insert(current_id.clone(), NodeState::Visiting);
        path.push(current_group.full_name(symbol_table));

        for subgroup in current_group.subgroups(symbol_table) {
            self.detect_cycle(symbol_table, subgroup, path);
        }

        path.pop();
        self.node_states.insert(current_id, NodeState::Visited);
    }
}

impl SymbolTableChecker for NoOrchestrationGroupCycles {
    fn check_group(&mut self, symbol_table: &SymbolTable, group: &OrchestrationGroupSymbol) {
        if self.node_states.contains_key(&group.id()) {
            return;
        }

        // We only start cycle detection from "top-level" groups (those that are not subgroups of any other group)
        // to avoid redundant work, but after_checks will catch any disconnected cycles.
        if group.supergroups(symbol_table).is_empty() {
            let mut path = Vec::new();
            self.detect_cycle(symbol_table, group, &mut path);
        }
    }

    fn after_checks(&mut self, symbol_table: &SymbolTable) {
        // Any group not yet visited must be part of a cycle (or its parent is)
        let all_groups = symbol_table.get_all_group_symbols();
        for group in all_groups {
            if !self.node_states.contains_key(&group.id()) {
                let mut path = Vec::new();
                self.detect_cycle(symbol_table, group, &mut path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FindingSeverity;
    use crate::context_condition::ContextCondition;
    use std::path::PathBuf;
    use vsidl_v1::syntax::host::Vm;
    use vsidl_v1::syntax::host::vm::Orchestration;
    use vsidl_v1::syntax::host::vm::orchestration::OrchestrationGroup;
    use vsidl_v1::syntax::{Host, VsidlEntry};
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;
    use vsidl_v1_symbols::symbol_table_linker::SymbolTableLinker;

    #[test]
    fn test_group_cycle_error() {
        // GIVEN a catalog with a cycle in group relationships
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut host = Host::new();
        host.name = "host1".to_string();

        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        let mut orch = Orchestration::new();

        let mut group1 = OrchestrationGroup::new();
        group1.name = "group1".to_string();
        group1.subgroup_of.push("group2".to_string());
        orch.group.push(group1);

        let mut group2 = OrchestrationGroup::new();
        group2.name = "group2".to_string();
        group2.subgroup_of.push("group1".to_string()); // Cycle
        orch.group.push(group2);

        vm.orchestration = protobuf::MessageField::some(orch);
        host.vm.push(vm);
        vsidl_entry.host.push(host);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        // WHEN executing context condition
        let mut check = NoOrchestrationGroupCycles::default();
        check.check_linked_symbol_table(linker.symbol_table());

        // THEN should have found error
        assert!(check.any_finding_contains(FindingSeverity::Error, "Cycle detected"));
        assert!(check.is_err());
    }

    #[test]
    fn test_group_no_cycle_ok() {
        // GIVEN a catalog with no cycle
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut host = Host::new();
        host.name = "host1".to_string();

        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        let mut orch = Orchestration::new();

        let mut group1 = OrchestrationGroup::new();
        group1.name = "group1".to_string();
        orch.group.push(group1);

        let mut group2 = OrchestrationGroup::new();
        group2.name = "group2".to_string();
        group2.subgroup_of.push("group1".to_string());
        orch.group.push(group2);

        vm.orchestration = protobuf::MessageField::some(orch);
        host.vm.push(vm);
        vsidl_entry.host.push(host);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        // WHEN executing context condition
        let mut check = NoOrchestrationGroupCycles::default();
        check.check_linked_symbol_table(linker.symbol_table());

        // THEN should be ok
        assert!(check.is_ok());
    }

    #[test]
    fn test_group_diamond_no_cycle_ok() {
        // GIVEN a catalog with a 'diamond' shape hierarchy (DAG, no cycle)
        // D is subgroup of B and C. B and C are subgroups of A.
        // A -> B -> D
        // A -> C -> D
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut host = Host::new();
        host.name = "host1".to_string();

        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        let mut orch = Orchestration::new();

        let mut group_a = OrchestrationGroup::new();
        group_a.name = "A".to_string();
        orch.group.push(group_a);

        let mut group_b = OrchestrationGroup::new();
        group_b.name = "B".to_string();
        group_b.subgroup_of.push("A".to_string());
        orch.group.push(group_b);

        let mut group_c = OrchestrationGroup::new();
        group_c.name = "C".to_string();
        group_c.subgroup_of.push("A".to_string());
        orch.group.push(group_c);

        let mut group_d = OrchestrationGroup::new();
        group_d.name = "D".to_string();
        group_d.subgroup_of.push("B".to_string());
        group_d.subgroup_of.push("C".to_string());
        orch.group.push(group_d);

        vm.orchestration = protobuf::MessageField::some(orch);
        host.vm.push(vm);
        vsidl_entry.host.push(host);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        // WHEN executing context condition
        let mut check = NoOrchestrationGroupCycles::default();
        check.check_linked_symbol_table(linker.symbol_table());

        // THEN should be ok (no cycle)
        assert!(check.is_ok());
    }

    #[test]
    fn test_false_positive_regression() {
        // GIVEN a hierarchy where two different paths lead to a cycle.
        // Root1 -> A -> B <-> C (Cycle)
        // Root2 -> A

        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut host = Host::new();
        host.name = "host1".to_string();

        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        let mut orch = Orchestration::new();

        // B <-> C (Cycle)
        let mut group_b = OrchestrationGroup::new();
        group_b.name = "B".to_string();
        group_b.subgroup_of.push("C".to_string());
        group_b.subgroup_of.push("A".to_string()); // A -> B
        orch.group.push(group_b);

        let mut group_c = OrchestrationGroup::new();
        group_c.name = "C".to_string();
        group_c.subgroup_of.push("B".to_string());
        orch.group.push(group_c);

        // A
        let mut group_a = OrchestrationGroup::new();
        group_a.name = "A".to_string();
        group_a.subgroup_of.push("Root1".to_string());
        group_a.subgroup_of.push("Root2".to_string());
        orch.group.push(group_a);

        // Root1
        let mut root1 = OrchestrationGroup::new();
        root1.name = "Root1".to_string();
        orch.group.push(root1);

        // Root2
        let mut root2 = OrchestrationGroup::new();
        root2.name = "Root2".to_string();
        orch.group.push(root2);

        vm.orchestration = protobuf::MessageField::some(orch);
        host.vm.push(vm);
        vsidl_entry.host.push(host);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        // WHEN executing context condition
        let mut check = NoOrchestrationGroupCycles::default();
        check.check_linked_symbol_table(linker.symbol_table());

        // THEN should have found ONLY the real cycle (B <-> C) reachable from Root1
        // (It won't be reported again from Root2 because the nodes are already Visited)
        assert!(check.any_finding_contains(FindingSeverity::Error, "Root1 ->"));
        assert!(check.any_finding_contains(FindingSeverity::Error, ".B ->"));
        assert!(check.any_finding_contains(FindingSeverity::Error, ".C ->"));

        let findings = check.finding_collector().findings();
        for finding in &findings {
            if finding.severity == FindingSeverity::Error {
                // The bug causes false positives like "Cycle detected ... Root2 -> A"
                assert!(
                    !finding.message.contains("Root2 ->"),
                    "False positive detected: {}",
                    finding.message
                );
            }
        }
    }
}
