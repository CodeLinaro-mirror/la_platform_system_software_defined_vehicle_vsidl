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
use vsidl_v1::syntax::host::vm::service_bundle_instance::InstanceOrchestration;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;

pub const CUSTOM_MODE_MAX_LENGTH_BYTES: usize = 56;

#[derive(Debug, Default)]
pub struct CustomModeNameTooLong {
    finding_collector: FindingCollector,
}

impl_context_condition!(CustomModeNameTooLong);

impl VsidlVisitor for CustomModeNameTooLong {
    fn start_visit_instance_orchestration(&mut self, node: &InstanceOrchestration) {
        for (index, mode) in node.custom_mode.iter().enumerate() {
            if mode.len() > CUSTOM_MODE_MAX_LENGTH_BYTES {
                self.finding_collector.error(
                    FindingId::CustomModeNameTooLong,
                    format!(
                        "Custom mode name '{}' exceeds the length limit of {} characters.",
                        mode, CUSTOM_MODE_MAX_LENGTH_BYTES
                    ),
                    Some(format!("Exceeds {} characters", CUSTOM_MODE_MAX_LENGTH_BYTES)),
                    vec![node.custom_mode_span.get(index).cloned()],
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
    use vsidl_v1::syntax::{Host, VsidlEntry};
    use vsidl_v1_common::Catalog;

    #[test]
    fn test_custom_mode_too_long_error() {
        let long_mode = "A".repeat(57);
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        let mut orch = InstanceOrchestration::new();
        orch.custom_mode.push(long_mode.clone());
        orch.custom_mode_span.push(vsidl_v1::span::Span::default());
        inst.orchestration = protobuf::MessageField::some(orch);
        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = CustomModeNameTooLong::default();
        check.check_catalog(&catalog);

        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            &format!("exceeds the length limit of {} characters", CUSTOM_MODE_MAX_LENGTH_BYTES)
        ));
        assert!(check.is_err());
    }

    #[test]
    fn test_custom_mode_short_ok() {
        let short_mode = "A".repeat(56);
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        let mut orch = InstanceOrchestration::new();
        orch.custom_mode.push(short_mode);
        orch.custom_mode_span.push(vsidl_v1::span::Span::default());
        inst.orchestration = protobuf::MessageField::some(orch);
        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = CustomModeNameTooLong::default();
        check.check_catalog(&catalog);

        assert!(check.is_ok());
    }
}
