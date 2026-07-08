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
use vsidl_v1::syntax::VsidlEntry;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;

#[derive(Debug, Default)]
pub struct ApexNameConvention {
    finding_collector: FindingCollector,
    package: String,
}

impl_context_condition!(ApexNameConvention);

impl VsidlVisitor for ApexNameConvention {
    fn start_visit_vsidl_entry(&mut self, node: &VsidlEntry) {
        self.package = node.package.clone();
    }

    fn start_visit_apex(&mut self, node: &Apex) {
        let name_derived_from_package = node.name_span.clone().into_option().is_none();
        let name = if name_derived_from_package {
            self.package.split('.').next_back().unwrap_or("")
        } else {
            &node.name
        };
        let span = if name_derived_from_package {
            node.span.clone().into_option()
        } else {
            node.name_span.clone().into_option()
        };

        // 1. Must be lowercase letters, dots, underscores, and numbers only.
        if !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_')
        {
            self.finding_collector.error(
                FindingId::ApexNameConvention,
                format!(
                    "APEX name '{}'{} contains invalid characters. Must consist of lowercase letters, dots, underscores, and numbers only.",
                    name,
                    if name_derived_from_package {" (derived from package)"} else {""}
                ),
                None,
                vec![span.clone()],
            );
        }

        // 2. Must start with a lowercase letter [a-z].
        if let Some(first) = name.chars().next() {
            if !first.is_ascii_lowercase() {
                self.finding_collector.error(
                    FindingId::ApexNameConvention,
                    format!(
                        "APEX name '{}'{} must start with a lowercase letter [a-z].",
                        name,
                        if name_derived_from_package { " (derived from package)" } else { "" }
                    ),
                    None,
                    vec![span.clone()],
                );
            }
        } else {
            // Empty name
            self.finding_collector.error(
                FindingId::ApexNameConvention,
                if self.package.is_empty() {
                    "APEX name must be provided if the file has no package."
                } else {
                    "APEX name must not be empty."
                },
                None,
                vec![span.clone()],
            );
        }

        // 3. Must end with a lowercase letter or number [a-z0-9].
        if let Some(last) = name.chars().last() {
            if !last.is_ascii_lowercase() && !last.is_ascii_digit() {
                self.finding_collector.error(
                    FindingId::ApexNameConvention,
                    format!(
                        "APEX name '{}'{} must end with a lowercase letter or number [a-z0-9].",
                        name,
                        if name_derived_from_package { " (derived from package)" } else { "" }
                    ),
                    None,
                    vec![span.clone()],
                );
            }
        }

        // 4. Must not contain consecutive dots ..
        if name.contains("..") {
            self.finding_collector.error(
                FindingId::ApexNameConvention,
                format!(
                    "APEX name '{}'{} must not contain consecutive dots.",
                    name,
                    if name_derived_from_package { " (derived from package)" } else { "" }
                ),
                None,
                vec![span.clone()],
            );
        }
    }

    fn end_visit_vsidl_entry(&mut self, _node: &VsidlEntry) {
        self.package.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FindingSeverity;
    use crate::context_condition::ContextCondition;
    use std::path::PathBuf;
    use vsidl_v1::syntax::VsidlEntry;
    use vsidl_v1_common::Catalog;

    #[test]
    fn test_apex_name_convention_valid() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut apex = Apex::new();
        apex.name_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        apex.name = "com.google.sdv.my_sample".to_string();
        vsidl_entry.apex.push(apex);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = ApexNameConvention::default();
        check.check_catalog(&catalog);
        assert!(check.is_ok());
    }

    #[test]
    fn test_apex_name_convention_invalid_start() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut apex = Apex::new();
        apex.name_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        apex.name = ".com.google".to_string();
        vsidl_entry.apex.push(apex);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = ApexNameConvention::default();
        check.check_catalog(&catalog);
        assert!(
            check
                .any_finding_contains(FindingSeverity::Error, "must start with a lowercase letter")
        );
        assert!(check.is_err());
    }

    #[test]
    fn test_apex_name_convention_invalid_end() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut apex = Apex::new();
        apex.name_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        apex.name = "com.google.".to_string();
        vsidl_entry.apex.push(apex);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = ApexNameConvention::default();
        check.check_catalog(&catalog);
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "must end with a lowercase letter or number"
        ));
        assert!(check.is_err());
    }

    #[test]
    fn test_apex_name_convention_consecutive_dots() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut apex = Apex::new();
        apex.name_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        apex.name = "com..google".to_string();
        vsidl_entry.apex.push(apex);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = ApexNameConvention::default();
        check.check_catalog(&catalog);
        assert!(
            check.any_finding_contains(FindingSeverity::Error, "must not contain consecutive dots")
        );
        assert!(check.is_err());
    }

    #[test]
    fn test_apex_name_convention_invalid_chars() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut apex = Apex::new();
        apex.name_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        apex.name = "Com.Google".to_string();
        vsidl_entry.apex.push(apex);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = ApexNameConvention::default();
        check.check_catalog(&catalog);
        assert!(check.any_finding_contains(FindingSeverity::Error, "contains invalid characters"));
        assert!(check.is_err());
    }

    #[test]
    fn test_apex_name_convention_empty_derived_name() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "".to_string();
        let apex = Apex::new();
        vsidl_entry.apex.push(apex);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = ApexNameConvention::default();
        check.check_catalog(&catalog);
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "APEX name must be provided if the file has no package."
        ));
        assert!(check.is_err());
    }

    #[test]
    fn test_apex_name_convention_valid_derived_name() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv.my_sample".to_string();
        let apex = Apex::new();
        vsidl_entry.apex.push(apex);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = ApexNameConvention::default();
        check.check_catalog(&catalog);
        assert!(check.is_ok());
    }
}
