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

use crate::{impl_context_condition, FindingCollector, FindingId};
use vsidl_v1::syntax::host::vm::GroupsStates;
use vsidl_v1::syntax::host::vm::InstancesStates;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;

#[derive(Debug, Default)]
pub struct OrchestrationStatesNotEmpty {
    finding_collector: FindingCollector,
}

impl_context_condition!(OrchestrationStatesNotEmpty);

impl VsidlVisitor for OrchestrationStatesNotEmpty {
    fn start_visit_groups_states(&mut self, node: &GroupsStates) {
        if node.create.is_empty() && node.start.is_empty() && node.destroy.is_empty() {
            self.finding_collector.warn(
                FindingId::GroupsStatesNotEmpty,
                "Orchestration 'groups_states' block is empty. It should contain at least one item in 'create', 'start', or 'destroy'.",
                Some("Should contain at least 'create', 'start', or 'destroy'".to_string()),
                vec![node.span.clone().into_option()],
            );
        }
    }

    fn start_visit_instances_states(&mut self, node: &InstancesStates) {
        if node.create.is_empty() && node.start.is_empty() && node.destroy.is_empty() {
            self.finding_collector.warn(
                FindingId::InstancesStatesNotEmpty,
                "Orchestration 'instances_states' block is empty. It should contain at least one item in 'create', 'start', or 'destroy'.",
                Some("Should contain at least 'create', 'start', or 'destroy'".to_string()),
                vec![node.span.clone().into_option()],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context_condition::ContextCondition;
    use crate::FindingSeverity;
    use std::path::PathBuf;
    use vsidl_v1::syntax::host::vm::orchestration::OrchestrationState;
    use vsidl_v1::syntax::host::vm::service_bundle_instance::instance_orchestration::OrchestrationState as InstOrchState;
    use vsidl_v1::syntax::host::vm::service_bundle_instance::InstanceOrchestration;
    use vsidl_v1::syntax::host::vm::Orchestration;
    use vsidl_v1::syntax::host::vm::ServiceBundleInstance;
    use vsidl_v1::syntax::host::Vm;
    use vsidl_v1::syntax::{Host, VsidlEntry};
    use vsidl_v1_common::Catalog;

    #[test]
    fn test_instances_states_empty_warning() {
        // GIVEN a catalog with empty instances_states
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        let mut orch = InstanceOrchestration::new();
        let mut state = InstOrchState::new();
        state.instances_states = protobuf::MessageField::some(InstancesStates::new());
        orch.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch);
        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = OrchestrationStatesNotEmpty::default();
        check.check_catalog(&catalog);

        assert!(check.has_findings());
        assert!(check.any_finding_contains(FindingSeverity::Warn, "is empty"));
    }

    #[test]
    fn test_instances_states_not_empty_ok() {
        // GIVEN a catalog with non-empty instances_states
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        let mut orch = InstanceOrchestration::new();
        let mut state = InstOrchState::new();
        let mut inst_states = InstancesStates::new();
        inst_states.start.push("inst1".to_string());
        state.instances_states = protobuf::MessageField::some(inst_states);
        orch.state.push(state);
        inst.orchestration = protobuf::MessageField::some(orch);
        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = OrchestrationStatesNotEmpty::default();
        check.check_catalog(&catalog);

        assert!(check.is_ok());
    }

    #[test]
    fn test_groups_states_empty_warning() {
        // GIVEN a catalog with empty groups_states
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut orch = Orchestration::new();
        let mut state = OrchestrationState::new();
        state.groups_states = protobuf::MessageField::some(GroupsStates::new());
        orch.state.push(state);
        vm.orchestration = protobuf::MessageField::some(orch);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = OrchestrationStatesNotEmpty::default();
        check.check_catalog(&catalog);

        assert!(check.has_findings());
        assert!(check.any_finding_contains(FindingSeverity::Warn, "is empty"));
    }

    #[test]
    fn test_groups_states_not_empty_ok() {
        // GIVEN a catalog with non-empty groups_states
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut orch = Orchestration::new();
        let mut state = OrchestrationState::new();
        let mut grp_states = GroupsStates::new();
        grp_states.start.push("grp1".to_string());
        state.groups_states = protobuf::MessageField::some(grp_states);
        orch.state.push(state);
        vm.orchestration = protobuf::MessageField::some(orch);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = OrchestrationStatesNotEmpty::default();
        check.check_catalog(&catalog);

        assert!(check.is_ok());
    }
}
