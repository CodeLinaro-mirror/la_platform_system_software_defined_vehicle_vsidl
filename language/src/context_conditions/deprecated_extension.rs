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

use super::{FindingCollector, FindingId};
use crate::impl_context_condition;
use vsidl_v1::syntax::{ServiceBundle, VsidlEntry};
use vsidl_v1_common::VsidlVisitor;

#[derive(Debug, Default)]
pub struct DeprecatedExtension {
    finding_collector: FindingCollector,
}
impl_context_condition!(DeprecatedExtension);

/// Issues a warning if a VSIDL file uses extensions
impl VsidlVisitor for DeprecatedExtension {
    fn start_visit_vsidl_entry(&mut self, node: &VsidlEntry) {
        if !node.extension.is_empty() {
            self.finding_collector.warn(
                FindingId::DeprecatedExtension,
                "VSIDL extensions are deprecated".to_string(),
                Some("Remove the 'extension' block from your VSIDL file.".to_string()),
                vec![node.span.clone().into_option()],
            );
        }
    }

    fn start_visit_service_bundle(&mut self, node: &ServiceBundle) {
        if !node.extension.is_empty() {
            self.finding_collector.warn(
                FindingId::DeprecatedExtension,
                "VSIDL extensions are deprecated".to_string(),
                Some("Remove the 'extension' block from your VSIDL file.".to_string()),
                vec![node.span.clone().into_option()],
            );
        }
    }
}

#[cfg(test)]
mod test {
    use crate::FindingSeverity;
    use crate::context_condition::ContextCondition;
    use crate::deprecated_extension::DeprecatedExtension;
    use protobuf::well_known_types::any::Any;
    use vsidl_v1::syntax::{ServiceBundle, VsidlEntry};
    use vsidl_v1_common::VsidlVisitor;

    #[test]
    fn test_should_warn_on_top_level_extension() {
        // Given: A VsidlEntry with an extension
        let mut entry = VsidlEntry::new();
        entry.extension.push(Any::new());

        // When: Executing context condition
        let mut check = DeprecatedExtension::default();
        check.start_visit_vsidl_entry(&entry);

        // Then: Should have found warning
        assert!(check.has_findings());
        assert!(check.any_finding_contains(FindingSeverity::Warn, "deprecated"));
    }

    #[test]
    fn test_should_warn_on_service_bundle_extension() {
        // Given: A ServiceBundle with an extension
        let mut bundle = ServiceBundle::new();
        bundle.extension.push(Any::new());

        // When: Executing context condition
        let mut check = DeprecatedExtension::default();
        check.start_visit_service_bundle(&bundle);

        // Then: Should have found warning
        assert!(check.has_findings());
        assert!(check.any_finding_contains(FindingSeverity::Warn, "deprecated"));
    }
}
