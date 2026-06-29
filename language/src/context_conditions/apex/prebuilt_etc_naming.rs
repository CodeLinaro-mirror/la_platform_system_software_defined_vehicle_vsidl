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
use vsidl_v1::syntax::Apex;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;

/// Enforces that the values of the `prebuilt_etc` field follow Soong's naming rules.
#[derive(Debug, Default)]
pub struct PrebuiltEtcNaming {
    finding_collector: FindingCollector,
}

impl_context_condition!(PrebuiltEtcNaming);

impl PrebuiltEtcNaming {
    fn is_valid_module_name(name: &str) -> bool {
        if name.is_empty() {
            return false;
        }
        // This rule was adapted from the allowedSpecialCharsInModuleNames function
        // in build/blueprint/name_interface.go
        for c in name.chars() {
            let allowed_special = matches!(c, '_' | '-' | '.' | '/' | '@' | '+' | '&');
            if !(c.is_ascii_alphanumeric() || allowed_special) {
                return false;
            }
        }
        true
    }
}

impl VsidlVisitor for PrebuiltEtcNaming {
    fn start_visit_apex(&mut self, apex: &Apex) {
        for (i, prebuilt) in apex.prebuilt_etc.iter().enumerate() {
            if !Self::is_valid_module_name(prebuilt) {
                let span = apex.prebuilt_etc_span.get(i).cloned();
                self.finding_collector.error(
                    FindingId::PrebuiltEtcNaming,
                    format!(
                        "Invalid module name '{}' in 'prebuilt_etc' of APEX '{}'. Only letters, digits, and the special characters '_', '-', '.', '/', '@', '+', '&' are allowed.",
                        prebuilt, apex.name
                    ),
                    Some("Only letters, digits, and the special characters '_', '-', '.', '/', '@', '+', '&' are allowed.".to_string()),
                    vec![span],
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context_condition::ContextCondition;
    use vsidl_v1_common::Catalog;

    #[test]
    fn test_valid_prebuilt_etc() {
        let mut apex = vsidl_v1::syntax::Apex::new();
        apex.name = "MyApex".to_string();
        apex.prebuilt_etc.push("my_module".to_string());
        apex.prebuilt_etc.push("another-module.xml".to_string());
        apex.prebuilt_etc.push("module/with/path".to_string());
        apex.prebuilt_etc.push("module@v1+v2&v3".to_string());

        let mut vsidl_entry = vsidl_v1::syntax::VsidlEntry::new();
        vsidl_entry.apex.push(apex);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut condition = PrebuiltEtcNaming::default();
        condition.check_catalog(&catalog);

        assert!(condition.is_ok());
    }

    #[test]
    fn test_invalid_prebuilt_etc_space() {
        let mut apex = vsidl_v1::syntax::Apex::new();
        apex.name = "MyApex".to_string();
        apex.prebuilt_etc.push("my module".to_string());

        let mut vsidl_entry = vsidl_v1::syntax::VsidlEntry::new();
        vsidl_entry.apex.push(apex);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut condition = PrebuiltEtcNaming::default();
        condition.check_catalog(&catalog);

        assert!(condition.is_err());
        assert!(condition.any_finding_contains(
            crate::FindingSeverity::Error,
            "Invalid module name 'my module'"
        ));
    }

    #[test]
    fn test_invalid_prebuilt_etc_empty() {
        let mut apex = vsidl_v1::syntax::Apex::new();
        apex.name = "MyApex".to_string();
        apex.prebuilt_etc.push("".to_string());

        let mut vsidl_entry = vsidl_v1::syntax::VsidlEntry::new();
        vsidl_entry.apex.push(apex);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut condition = PrebuiltEtcNaming::default();
        condition.check_catalog(&catalog);

        assert!(condition.is_err());
        assert!(
            condition.any_finding_contains(crate::FindingSeverity::Error, "Invalid module name ''")
        );
    }

    #[test]
    fn test_invalid_prebuilt_etc_percent() {
        let mut apex = vsidl_v1::syntax::Apex::new();
        apex.name = "MyApex".to_string();
        apex.prebuilt_etc.push("module%name".to_string());

        let mut vsidl_entry = vsidl_v1::syntax::VsidlEntry::new();
        vsidl_entry.apex.push(apex);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut condition = PrebuiltEtcNaming::default();
        condition.check_catalog(&catalog);

        assert!(condition.is_err());
        assert!(condition.any_finding_contains(
            crate::FindingSeverity::Error,
            "Invalid module name 'module%name'"
        ));
    }
}
