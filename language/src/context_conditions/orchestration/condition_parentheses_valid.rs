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
use vsidl_v1::syntax::host::vm::orchestration::OrchestrationState as GroupOrchestrationState;
use vsidl_v1::syntax::host::vm::service_bundle_instance::instance_orchestration::OrchestrationState as InstanceOrchestrationState;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;

#[derive(Debug, Default)]
pub struct ConditionParenthesesValid {
    finding_collector: FindingCollector,
}

impl_context_condition!(ConditionParenthesesValid);

impl VsidlVisitor for ConditionParenthesesValid {
    fn start_visit_orchestration_state(&mut self, node: &GroupOrchestrationState) {
        self.check_condition(node.condition.as_deref(), &node.condition_span);
    }

    fn start_visit_instance_orchestration_state(&mut self, node: &InstanceOrchestrationState) {
        self.check_condition(node.condition.as_deref(), &node.condition_span);
    }
}

impl ConditionParenthesesValid {
    fn check_condition(
        &mut self,
        condition: Option<&str>,
        condition_span: &protobuf::MessageField<vsidl_v1::span::Span>,
    ) {
        if let Some(condition) = condition {
            let mut balance: i32 = 0;

            for c in condition.chars() {
                if c == '(' {
                    balance += 1;
                } else if c == ')' {
                    balance -= 1;
                }

                if balance < 0 {
                    break;
                }
            }

            if balance != 0 {
                self.finding_collector.error(
                    FindingId::ConditionParenthesesValid,
                    format!(
                        "Orchestration condition '{}' uses an invalid sequence of parentheses.",
                        condition
                    ),
                    Some("Invalid sequence of parentheses".to_string()),
                    vec![condition_span.clone().into_option()],
                );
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
    use vsidl_v1::syntax::host::vm::service_bundle_instance::instance_orchestration::OrchestrationState as InstOrchState;
    use vsidl_v1::syntax::{Host, VsidlEntry};
    use vsidl_v1_common::Catalog;

    #[test]
    fn test_condition_parentheses_mismatched_count_error() {
        // GIVEN a catalog with mismatched parentheses (mismatched opening/closing count)
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        let mut orch = InstanceOrchestration::new();
        let mut state = InstOrchState::new();
        state.condition = Some("(A && B".to_string());
        orch.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch);
        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = ConditionParenthesesValid::default();
        check.check_catalog(&catalog);

        assert!(
            check.any_finding_contains(FindingSeverity::Error, "invalid sequence of parentheses")
        );
        assert!(check.is_err());
    }

    #[test]
    fn test_condition_parentheses_negative_balance_error() {
        // GIVEN a catalog with mismatched parentheses (closing parenthesis before opening)
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        let mut orch = InstanceOrchestration::new();
        let mut state = InstOrchState::new();
        state.condition = Some("A) && (B".to_string());
        orch.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch);
        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = ConditionParenthesesValid::default();
        check.check_catalog(&catalog);

        assert!(check.is_err());
    }

    #[test]
    fn test_condition_parentheses_valid_ok() {
        // GIVEN a catalog with valid parentheses
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        let mut orch = InstanceOrchestration::new();
        let mut state = InstOrchState::new();
        state.condition = Some("((A && B) || C)".to_string());
        orch.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch);
        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = ConditionParenthesesValid::default();
        check.check_catalog(&catalog);

        assert!(check.is_ok());
    }
}
