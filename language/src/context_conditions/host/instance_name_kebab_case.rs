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
use vsidl_v1::syntax::host::vm::ServiceBundleInstance;
use vsidl_v1_common::VsidlVisitor;

#[derive(Debug, Default)]
pub struct InstanceNameKebabCase {
    finding_collector: FindingCollector,
}

impl_context_condition!(InstanceNameKebabCase);
impl VsidlVisitor for InstanceNameKebabCase {
    fn start_visit_service_bundle_instance(&mut self, node: &ServiceBundleInstance) {
        for (i, name) in node.name.iter().enumerate() {
            if !is_kebab_case(name) {
                self.finding_collector.error(
                    FindingId::InstanceNameKebabCase,
                    format!(
                        "Service bundle instance name '{}' is not in kebab-case. It must consist of lowercase letters, numbers, and dashes, start with a lowercase letter, and not contain consecutive or trailing dashes.",
                        name
                    ),
                    Some("Must be in lowercase kebab-case".to_string()),
                    vec![node.name_span.get(i).cloned()],
                );
            }
        }
    }
}

fn is_kebab_case(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let mut chars = s.chars().peekable();

    // Must start with a lowercase letter [a-z]
    if let Some(c) = chars.next() {
        if !c.is_ascii_lowercase() {
            return false;
        }
    }

    while let Some(c) = chars.next() {
        if c == '-' {
            // Cannot have consecutive dashes
            if let Some(&next) = chars.peek() {
                if next == '-' {
                    return false;
                }
            } else {
                // Cannot end with a dash
                return false;
            }
        } else if !c.is_ascii_lowercase() && !c.is_ascii_digit() {
            // Only lowercase alphanumeric and dashes allowed
            return false;
        }
    }
    true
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
    fn test_instance_name_not_kebab_case_error() {
        let test_cases = vec![
            "UPPERCASE",
            "camelCase",
            "PascalCase",
            "trailing-",
            "-leading",
            "double--dash",
            "with space",
            "1starting-with-digit",
            "snake_case",
        ];

        for name in test_cases {
            let mut catalog = Catalog::new();
            let mut vsidl_entry = VsidlEntry::new();
            let mut host = Host::new();
            let mut vm = Vm::new();
            let mut instance = ServiceBundleInstance::new();
            instance.name.push(name.to_string());
            vm.service_bundle_instance.push(instance);
            host.vm.push(vm);
            vsidl_entry.host.push(host);
            catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

            let mut check = InstanceNameKebabCase::default();
            check.check_catalog(&catalog);

            assert!(check.is_err(), "Should have rejected invalid instance name: '{}'", name);
            assert!(check.any_finding_contains(FindingSeverity::Error, "is not in kebab-case"));
        }
    }

    #[test]
    fn test_instance_name_kebab_case_ok() {
        let test_cases = vec!["valid", "kebab-case", "with-digits-123", "v1"];

        for name in test_cases {
            let mut catalog = Catalog::new();
            let mut vsidl_entry = VsidlEntry::new();
            let mut host = Host::new();
            let mut vm = Vm::new();
            let mut instance = ServiceBundleInstance::new();
            instance.name.push(name.to_string());
            vm.service_bundle_instance.push(instance);
            host.vm.push(vm);
            vsidl_entry.host.push(host);
            catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

            let mut check = InstanceNameKebabCase::default();
            check.check_catalog(&catalog);

            assert!(check.is_ok(), "Should have accepted valid instance name: '{}'", name);
        }
    }
}
