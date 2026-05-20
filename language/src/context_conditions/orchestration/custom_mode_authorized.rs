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
use protobuf::Enum;
use sdv_vpm_api::power::PowerStateReport;
use sdv_vpm_api::vehicle::VpmVehicleState;
use std::collections::{HashMap, HashSet};
use vsidl_v1::span::Span;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;
use vsidl_v1_symbols::specific_symbols::service_bundle_instance_symbol::ServiceBundleInstanceSymbol;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Default)]
pub struct CustomModeAuthorized {
    finding_collector: FindingCollector,
    authorized_modes: HashSet<String>,
    // Maps custom mode used in conditions to its spans and using instance full name
    used_modes: HashMap<String, Vec<(String, Option<Span>)>>,
}

impl_context_condition_symtab!(CustomModeAuthorized);
impl VsidlVisitor for CustomModeAuthorized {}

fn is_power_state(s: &str) -> bool {
    PowerStateReport::from_str(s)
        .map(|v| v != PowerStateReport::REPORT_UNSPECIFIED)
        .unwrap_or(false)
}

fn is_vehicle_state(s: &str) -> bool {
    VpmVehicleState::from_str(s)
        .map(|v| v != VpmVehicleState::VEHICLE_STATE_UNSPECIFIED)
        .unwrap_or(false)
}

/// Simple extractor for leaf conditions from an orchestration condition string.
/// It splits by operators and parentheses and trims results.
fn extract_leaf_conditions(condition: &str) -> Vec<String> {
    condition
        .split(['&', '|', '!', '(', ')'])
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && s != &"true" && s != &"false")
        .map(|s| s.to_string())
        .collect()
}

impl SymbolTableChecker for CustomModeAuthorized {
    fn check_service_bundle_instance(
        &mut self,
        symbol_table: &SymbolTable,
        instance: &ServiceBundleInstanceSymbol,
    ) {
        let instance_fqn = instance.full_name(symbol_table);

        // 1. Collect authorized modes
        for mode in &instance.ast_node.orchestration.custom_mode {
            self.authorized_modes.insert(mode.clone());
        }

        // 2. Collect used modes in conditions
        for state in &instance.ast_node.orchestration.state {
            if let Some(condition) = state.condition.as_ref() {
                let condition_span = state
                    .condition_span
                    .clone()
                    .into_option()
                    .or_else(|| instance.span.clone().into_option());
                for leaf in extract_leaf_conditions(condition) {
                    if !is_power_state(&leaf) && !is_vehicle_state(&leaf) {
                        self.used_modes
                            .entry(leaf)
                            .or_default()
                            .push((instance_fqn.clone(), condition_span.clone()));
                    }
                }
            }
        }
    }

    fn after_checks(&mut self, _symbol_table: &SymbolTable) {
        for (mode, usages) in &self.used_modes {
            if !self.authorized_modes.contains(mode) {
                for (instance_fqn, span) in usages {
                    self.finding_collector.warn(
                        FindingId::CustomModeAuthorized,
                        format!(
                            "Service bundle instance '{}' uses custom mode '{}' in a condition, but this mode is not authorized to be published by any service bundle in the system.",
                            instance_fqn, mode
                        ),
                        Some(format!("Custom mode '{}' is not authorized", mode)),
                        vec![span.clone()],
                    );
                }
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
    use vsidl_v1::syntax::host::vm::ServiceBundleInstance;
    use vsidl_v1::syntax::host::vm::service_bundle_instance::InstanceOrchestration;
    use vsidl_v1::syntax::host::vm::service_bundle_instance::instance_orchestration::OrchestrationState;
    use vsidl_v1::syntax::{Host, ServiceBundle, VsidlEntry};
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;

    #[test]
    fn test_custom_mode_not_authorized_error() {
        // GIVEN a catalog where an instance uses an unauthorized custom mode
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut host = Host::new();
        host.name = "host1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm1".to_string();
        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());
        inst.service_bundle_manifest = "MyService".to_string();

        let mut orch = InstanceOrchestration::new();
        let mut state = OrchestrationState::new();
        state.condition = Some("BATTERY_CRITICAL".to_string());
        orch.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch);

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = CustomModeAuthorized::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should have found warning
        assert!(check.is_ok());
        assert!(check.any_finding_contains(
            FindingSeverity::Warn,
            "uses custom mode 'BATTERY_CRITICAL' in a condition, but this mode is not authorized"
        ));
    }

    #[test]
    fn test_custom_mode_authorized_ok() {
        // GIVEN a catalog where a custom mode is authorized
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut host = Host::new();
        host.name = "host1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        // Publisher instance
        let mut inst1 = ServiceBundleInstance::new();
        inst1.name.push("inst1".to_string());
        inst1.service_bundle_manifest = "MyService".to_string();
        let mut orch1 = InstanceOrchestration::new();
        orch1.custom_mode.push("BATTERY_CRITICAL".to_string());
        inst1.orchestration = protobuf::MessageField::some(orch1);
        vm.service_bundle_instance.push(inst1);

        // Subscriber instance
        let mut inst2 = ServiceBundleInstance::new();
        inst2.name.push("inst2".to_string());
        inst2.service_bundle_manifest = "MyService".to_string();
        let mut orch2 = InstanceOrchestration::new();
        let mut state = OrchestrationState::new();
        state.condition = Some("BATTERY_CRITICAL".to_string());
        orch2.state.push(state);
        inst2.orchestration = protobuf::MessageField::some(orch2);
        vm.service_bundle_instance.push(inst2);

        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = CustomModeAuthorized::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should be ok and no warnings
        assert!(check.is_ok());
        assert!(!check.has_findings());
    }

    #[test]
    fn test_boolean_literals_are_ignored() {
        // GIVEN a catalog where an instance uses boolean literals in conditions
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut host = Host::new();
        host.name = "host1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm1".to_string();
        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());
        inst.service_bundle_manifest = "MyService".to_string();

        let mut orch = InstanceOrchestration::new();
        let mut state = OrchestrationState::new();
        state.condition = Some("true & !false".to_string());
        orch.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch);

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);

        // WHEN executing context condition
        let mut check = CustomModeAuthorized::default();
        check.check_symbol_table(creator.symbol_table());

        // THEN should be ok and no warnings
        assert!(check.is_ok());
        assert!(!check.has_findings());
    }
}
