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
pub struct CustomModeCharsetValid {
    finding_collector: FindingCollector,
}

impl_context_condition!(CustomModeCharsetValid);

fn is_valid_custom_mode_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.'
}

impl VsidlVisitor for CustomModeCharsetValid {
    fn start_visit_instance_orchestration(&mut self, node: &InstanceOrchestration) {
        for (index, mode) in node.custom_mode.iter().enumerate() {
            if !mode.chars().all(is_valid_custom_mode_char) {
                self.finding_collector.error(
                    FindingId::CustomModeCharsetValid,
                    format!(
                        "Custom mode name '{}' contains invalid characters. Only letters, numbers, dashes, dots and underscores are allowed.",
                        mode
                    ),
                    Some("Contains invalid characters".to_string()),
                    vec![node.custom_mode_span.get(index).cloned()],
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
    fn test_custom_mode_invalid_charset_error() {
        let invalid_modes = vec!["BATTERY@CRITICAL", "MODE WITH SPACE", "MODE!", "MODE#", "MODE/"];

        for mode in invalid_modes {
            let mut catalog = Catalog::new();
            let mut vsidl_entry = VsidlEntry::new();
            let mut host = Host::new();
            let mut vm = Vm::new();
            let mut inst = ServiceBundleInstance::new();
            let mut orch = InstanceOrchestration::new();
            orch.custom_mode.push(mode.to_string());
            orch.custom_mode_span.push(vsidl_v1::span::Span::default());
            inst.orchestration = protobuf::MessageField::some(orch);
            vm.service_bundle_instance.push(inst);
            host.vm.push(vm);
            vsidl_entry.host.push(host);
            catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

            let mut check = CustomModeCharsetValid::default();
            check.check_catalog(&catalog);

            assert!(check.is_err(), "Should have rejected invalid custom mode: '{}'", mode);
            assert!(
                check.any_finding_contains(FindingSeverity::Error, "contains invalid characters")
            );
        }
    }

    #[test]
    fn test_custom_mode_valid_charset_ok() {
        let valid_modes = vec!["BATTERY_CRITICAL", "mode-123", "sdv.test.MODE"];

        for mode in valid_modes {
            let mut catalog = Catalog::new();
            let mut vsidl_entry = VsidlEntry::new();
            let mut host = Host::new();
            let mut vm = Vm::new();
            let mut inst = ServiceBundleInstance::new();
            let mut orch = InstanceOrchestration::new();
            orch.custom_mode.push(mode.to_string());
            orch.custom_mode_span.push(vsidl_v1::span::Span::default());
            inst.orchestration = protobuf::MessageField::some(orch);
            vm.service_bundle_instance.push(inst);
            host.vm.push(vm);
            vsidl_entry.host.push(host);
            catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

            let mut check = CustomModeCharsetValid::default();
            check.check_catalog(&catalog);

            assert!(check.is_ok(), "Should have accepted valid custom mode: '{}'", mode);
        }
    }
}
