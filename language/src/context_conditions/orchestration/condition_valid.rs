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
use vsidl_v1_pest_parser::condition_parser;

#[derive(Debug, Default)]
pub struct ConditionValid {
    finding_collector: FindingCollector,
}

impl_context_condition!(ConditionValid);

impl VsidlVisitor for ConditionValid {
    fn start_visit_orchestration_state(&mut self, node: &GroupOrchestrationState) {
        self.check_condition(node.condition.as_deref(), &node.condition_span);
    }

    fn start_visit_instance_orchestration_state(&mut self, node: &InstanceOrchestrationState) {
        self.check_condition(node.condition.as_deref(), &node.condition_span);
    }
}

impl ConditionValid {
    fn check_condition(
        &mut self,
        condition: Option<&str>,
        condition_span: &protobuf::MessageField<vsidl_v1::span::Span>,
    ) {
        if let Some(condition) = condition {
            if let Err(e) = condition_parser::parse(condition) {
                self.finding_collector.error(
                    FindingId::ConditionValid,
                    format!("Invalid orchestration condition '{}': {}", condition, e),
                    Some("Invalid orchestration condition".to_string()),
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
    fn test_condition_valid_error() {
        // GIVEN a catalog with an invalid orchestration condition
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        let mut orch = InstanceOrchestration::new();
        let mut state = InstOrchState::new();
        state.condition = Some("(A && )".to_string());
        orch.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch);
        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = ConditionValid::default();
        check.check_catalog(&catalog);

        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "Invalid orchestration condition '(A && )'"
        ));
    }

    #[test]
    fn test_condition_valid_ok() {
        // GIVEN a catalog with a valid orchestration condition
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        let mut orch = InstanceOrchestration::new();
        let mut state = InstOrchState::new();
        state.condition = Some("((A && B) || !C)".to_string());
        orch.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch);
        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = ConditionValid::default();
        check.check_catalog(&catalog);

        assert!(check.is_ok());
    }
}
