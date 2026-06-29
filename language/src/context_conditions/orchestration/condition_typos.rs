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

use crate::{FindingCollector, FindingId, impl_context_condition};
use protobuf::Enum;
use sdv_vpm_api::power::PowerStateReport;
use sdv_vpm_api::vehicle::VpmVehicleState;

use vsidl_v1::syntax::host::vm::orchestration::OrchestrationState as GroupOrchestrationState;
use vsidl_v1::syntax::host::vm::service_bundle_instance::instance_orchestration::OrchestrationState as InstanceOrchestrationState;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;

#[derive(Debug, Default)]
pub struct ConditionTypos {
    finding_collector: FindingCollector,
    valid_states: Vec<String>,
}

impl_context_condition!(ConditionTypos);

impl VsidlVisitor for ConditionTypos {
    fn start_visit_catalog(&mut self, _catalog: &vsidl_v1_common::Catalog) {
        self.valid_states = get_all_state_strings();
    }

    fn start_visit_orchestration_state(&mut self, node: &GroupOrchestrationState) {
        self.check_condition(node.condition.as_deref(), &node.condition_span);
    }

    fn start_visit_instance_orchestration_state(&mut self, node: &InstanceOrchestrationState) {
        self.check_condition(node.condition.as_deref(), &node.condition_span);
    }
}

impl ConditionTypos {
    fn check_condition(
        &mut self,
        condition: Option<&str>,
        condition_span: &protobuf::MessageField<vsidl_v1::span::Span>,
    ) {
        let Some(cond) = condition else {
            return;
        };

        let leaves = extract_leaf_conditions(cond);
        // We use a set to avoid repeating the same work if a leaf appears multiple times,
        // but we process all occurrences of each unique leaf.
        let mut processed_leaves = std::collections::HashSet::new();

        for leaf in leaves {
            if processed_leaves.insert(leaf.clone()) {
                self.check_leaf(&leaf, cond, condition_span);
            }
        }
    }

    fn check_leaf(
        &mut self,
        leaf: &str,
        cond: &str,
        condition_span: &protobuf::MessageField<vsidl_v1::span::Span>,
    ) {
        if self.valid_states.contains(&leaf.to_string()) {
            return;
        }

        let Some(similar) = self.find_similar_standard_state(leaf) else {
            return;
        };

        let spans = Self::get_typo_spans(leaf, cond, condition_span);
        for span in spans {
            self.report_typo_occurrence(leaf, &similar, span);
        }
    }

    fn find_similar_standard_state(&self, mode: &str) -> Option<String> {
        let mode_upper = mode.to_uppercase();

        // Likely edge cases that don't fit Levenshtein distance well
        if mode_upper == "POWER_ON" {
            return Some("ON".to_string());
        }

        let mut best_match = None;
        let mut min_distance = 3;

        for state in &self.valid_states {
            let state_upper = state.to_uppercase();
            if mode_upper == state_upper {
                return Some(state.to_string());
            }

            let dist = levenshtein_distance(&mode_upper, &state_upper);
            if dist < min_distance {
                min_distance = dist;
                best_match = Some(state);
            }
        }

        best_match.cloned()
    }

    fn get_typo_spans(
        typo: &str,
        cond: &str,
        condition_span: &protobuf::MessageField<vsidl_v1::span::Span>,
    ) -> Vec<Option<vsidl_v1::span::Span>> {
        cond.match_indices(typo)
            .map(|(idx, _)| {
                let mut specific_span = condition_span.clone().into_option();
                if let Some(span) = &mut specific_span {
                    span.start += idx as u32 + 1; // +1 for the opening quote
                    span.end = span.start + typo.len() as u32;
                }
                specific_span
            })
            .collect()
    }

    fn report_typo_occurrence(
        &mut self,
        typo: &str,
        suggestion: &str,
        span: Option<vsidl_v1::span::Span>,
    ) {
        self.finding_collector.warn(
            FindingId::ConditionTypos,
            format!(
                "Orchestration condition state '{}' looks like a typo. Did you mean '{}'?",
                typo, suggestion
            ),
            Some(format!("Did you mean '{}'?", suggestion)),
            vec![span],
        );
    }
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

fn get_all_state_strings() -> Vec<String> {
    let mut states: Vec<String> =
        PowerStateReport::VALUES.iter().map(|s| format!("{:?}", s)).collect();
    states.extend(VpmVehicleState::VALUES.iter().map(|s| format!("{:?}", s)));
    states
}

fn levenshtein_distance(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let mut dp = vec![vec![0; b_chars.len() + 1]; a_chars.len() + 1];

    #[allow(clippy::needless_range_loop)]
    for i in 0..=a_chars.len() {
        dp[i][0] = i;
    }
    #[allow(clippy::needless_range_loop)]
    for j in 0..=b_chars.len() {
        dp[0][j] = j;
    }

    for i in 0..a_chars.len() {
        for j in 0..b_chars.len() {
            let cost = if a_chars[i] == b_chars[j] { 0 } else { 1 };
            dp[i + 1][j + 1] =
                std::cmp::min(dp[i][j + 1] + 1, std::cmp::min(dp[i + 1][j] + 1, dp[i][j] + cost));
        }
    }
    dp[a_chars.len()][b_chars.len()]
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
    use vsidl_v1::syntax::host::vm::service_bundle_instance::instance_orchestration::OrchestrationState as InstOrchState;
    use vsidl_v1::syntax::{Host, VsidlEntry};
    use vsidl_v1_common::Catalog;

    #[test]
    fn test_condition_typos_warn() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        let mut orch = InstanceOrchestration::new();
        let mut state = InstOrchState::new();
        // ON is a valid state, ONN is a typo
        state.condition = Some("ONN && ON".to_string());
        orch.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch);
        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = ConditionTypos::default();
        check.check_catalog(&catalog);

        assert!(check.is_ok());
        assert!(
            check.any_finding_contains(
                FindingSeverity::Warn,
                "looks like a typo. Did you mean 'ON'?"
            )
        );
    }

    #[test]
    fn test_condition_typos_lowercase_warn() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        let mut orch = InstanceOrchestration::new();
        let mut state = InstOrchState::new();
        // park is not a valid state, but PARK is.
        state.condition = Some("park && ON".to_string());
        orch.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch);
        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = ConditionTypos::default();
        check.check_catalog(&catalog);

        assert!(check.is_ok());
        assert!(check.any_finding_contains(
            FindingSeverity::Warn,
            "looks like a typo. Did you mean 'PARK'?"
        ));
    }

    #[test]
    fn test_condition_typos_ok() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        let mut orch = InstanceOrchestration::new();
        let mut state = InstOrchState::new();
        // Valid states and a valid custom mode (not matching standard state typos)
        state.condition = Some("OFF && ON && CUSTOM_MODE".to_string());
        orch.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch);
        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = ConditionTypos::default();
        check.check_catalog(&catalog);

        assert!(check.is_ok());
    }
}
