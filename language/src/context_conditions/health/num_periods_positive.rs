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
use vsidl_v1::syntax::host::vm::service_bundle_instance::Health;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;

#[derive(Debug, Default)]
pub struct HealthNumPeriodsPositive {
    finding_collector: FindingCollector,
}

impl_context_condition!(HealthNumPeriodsPositive);

impl VsidlVisitor for HealthNumPeriodsPositive {
    fn start_visit_health(&mut self, node: &Health) {
        if node.num_periods == 0 {
            self.finding_collector.error(
                FindingId::HealthNumPeriodsPositive,
                "Health monitoring 'num_periods' must be greater than 0.",
                Some("Must be greater than 0".to_string()),
                vec![node.span.clone().into_option()],
            );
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
    use vsidl_v1::syntax::{Host, VsidlEntry};
    use vsidl_v1_common::Catalog;

    #[test]
    fn test_health_num_periods_zero_error() {
        // GIVEN a catalog with health num_periods = 0
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        let mut health = Health::new();
        health.num_periods = 0;
        inst.health = protobuf::MessageField::some(health);
        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = HealthNumPeriodsPositive::default();
        check.check_catalog(&catalog);

        assert!(check.is_err());
        assert!(check.any_finding_contains(FindingSeverity::Error, "must be greater than 0"));
    }

    #[test]
    fn test_health_num_periods_positive_ok() {
        // GIVEN a catalog with positive health num_periods
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        let mut health = Health::new();
        health.num_periods = 3;
        inst.health = protobuf::MessageField::some(health);
        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = HealthNumPeriodsPositive::default();
        check.check_catalog(&catalog);

        assert!(check.is_ok());
    }
}
