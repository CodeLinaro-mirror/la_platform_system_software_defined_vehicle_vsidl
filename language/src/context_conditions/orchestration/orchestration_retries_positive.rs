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
use vsidl_v1::syntax::host::vm::service_bundle_instance::InstanceOrchestration;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;

#[derive(Debug, Default)]
pub struct OrchestrationRetriesPositive {
    finding_collector: FindingCollector,
}

impl_context_condition!(OrchestrationRetriesPositive);

impl VsidlVisitor for OrchestrationRetriesPositive {
    fn start_visit_instance_orchestration(&mut self, node: &InstanceOrchestration) {
        if let Some(retries) = node.retries {
            if retries < 0 {
                self.finding_collector.error(
                    FindingId::OrchestrationRetriesPositive,
                    format!("Orchestration retries must be 0 or larger, but was {}", retries),
                    Some("Must be 0 or larger".to_string()),
                    vec![node.span.clone().into_option()],
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context_condition::ContextCondition;
    use crate::FindingSeverity;
    use std::path::PathBuf;
    use vsidl_v1::syntax::host::vm::ServiceBundleInstance;
    use vsidl_v1::syntax::host::Vm;
    use vsidl_v1::syntax::{Host, VsidlEntry};
    use vsidl_v1_common::Catalog;

    #[test]
    fn test_retries_negative_error() {
        // GIVEN a catalog with negative retries
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut instance = ServiceBundleInstance::new();
        let mut orch = InstanceOrchestration::new();
        orch.retries = Some(-1);
        instance.orchestration = protobuf::MessageField::some(orch);
        vm.service_bundle_instance.push(instance);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        // WHEN executing context condition
        let mut check = OrchestrationRetriesPositive::default();
        check.check_catalog(&catalog);

        // THEN should have found error
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "retries must be 0 or larger, but was -1"
        ));
    }

    #[test]
    fn test_retries_positive_ok() {
        // GIVEN a catalog with positive retries
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut instance = ServiceBundleInstance::new();
        let mut orch = InstanceOrchestration::new();
        orch.retries = Some(3);
        instance.orchestration = protobuf::MessageField::some(orch);
        vm.service_bundle_instance.push(instance);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        // WHEN executing context condition
        let mut check = OrchestrationRetriesPositive::default();
        check.check_catalog(&catalog);

        // THEN should be ok
        assert!(check.is_ok());
    }

    #[test]
    fn test_retries_zero_ok() {
        // GIVEN a catalog with zero retries
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut instance = ServiceBundleInstance::new();
        let mut orch = InstanceOrchestration::new();
        orch.retries = Some(0);
        instance.orchestration = protobuf::MessageField::some(orch);
        vm.service_bundle_instance.push(instance);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        // WHEN executing context condition
        let mut check = OrchestrationRetriesPositive::default();
        check.check_catalog(&catalog);

        // THEN should be ok
        assert!(check.is_ok());
    }
}
