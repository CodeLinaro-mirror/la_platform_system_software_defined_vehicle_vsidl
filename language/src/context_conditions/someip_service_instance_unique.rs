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
use std::collections::HashMap;
use vsidl_v1::broker_config::SdMode;
use vsidl_v1::id_mapping::SomeIpToSdv;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;

#[derive(Debug, Default)]
pub struct SomeIpServiceInstanceUnique {
    finding_collector: FindingCollector,
    // Key: (service_id, major_version, instance_id)
    // Value: List of blocks seen so far for this service instance
    groups: HashMap<(u32, u32, u32), Vec<SomeIpToSdv>>,
}

impl_context_condition!(SomeIpServiceInstanceUnique);

impl VsidlVisitor for SomeIpServiceInstanceUnique {
    fn start_visit_someip_to_sdv(&mut self, node: &SomeIpToSdv) {
        // 1. Check individual block validity (e.g., ANY minor version in MINIMUM mode)
        self.check_any_minor_validity(node);

        let key = (node.service_id, node.major_version, node.instance_id);

        // 2. Check for conflicts with already visited blocks in this group.
        // We clone the existing group to avoid borrowing `self` immutably while we mutably report findings.
        let existing_group = self.groups.get(&key).cloned();
        if let Some(group) = existing_group {
            for old_block in group {
                self.blocks_conflict(node, &old_block)
            }
        }

        // 3. Accumulate the block
        self.groups.entry(key).or_default().push(node.clone());
    }
}

impl SomeIpServiceInstanceUnique {
    fn check_any_minor_validity(&mut self, block: &SomeIpToSdv) {
        if block.minor_version == 0xFFFFFFFF {
            let sd_mode = block.sd_mode.as_ref().and_then(|e| e.enum_value().ok());
            match sd_mode {
                Some(SdMode::SD_MODE_MINIMUM_MINOR_VERSION) => {
                    self.finding_collector.error(
                        FindingId::SomeIpServiceInstanceMinimumModeAnyMinorInvalid,
                        format!(
                            "SOME/IP service instance definition for service_id={}, major_version={}, instance_id={} \
                             has minor_version=0xFFFFFFFF (ANY), which is invalid when sd_mode is MINIMUM_MINOR_VERSION.",
                            block.service_id, block.major_version, block.instance_id
                        ),
                        "Invalid minor version (0xFFFFFFFF) for sd_mode=MINIMUM_MINOR_VERSION".to_string().into(),
                        vec![block.minor_version_span.clone().into_option()],
                    );
                }
                None | Some(SdMode::SD_MODE_UNKNOWN) => {
                    self.finding_collector.warn(
                        FindingId::SomeIpServiceInstanceDefaultSdModeMustBeExactForAnyMinor,
                        format!(
                            "SOME/IP service instance definition for service_id={}, major_version={}, instance_id={} \
                             has minor_version=0xFFFFFFFF (ANY) with unspecified sd_mode. \
                             Note: This config requires that the broker's default sd_mode is EXACT_OR_ANY_MINOR_VERSION",
                            block.service_id, block.major_version, block.instance_id
                        ),
                        "Broker's default sd_mode must be set to EXACT_OR_ANY_MINOR_VERSION".to_string().into(),
                        vec![block.minor_version_span.clone().into_option()],
                    );
                }
                _ => {}
            }
        }
    }

    // Check if blocks with the same (service_id, major_version, instance_id) conflict in their minor version specification
    fn blocks_conflict(&mut self, a: &SomeIpToSdv, b: &SomeIpToSdv) {
        if a.minor_version == b.minor_version {
            // conflict no matter the mode
            self.finding_collector.error(
                FindingId::SomeIpServiceInstanceDuplicate,
                format!(
                    "Duplicate SOME/IP service instance mapping for service_id={}, major_version={}, instance_id={}, minor_version={}.",
                    a.service_id, a.major_version, a.instance_id, a.minor_version
                ),
                "Duplicate SOME/IP service instance definition".to_string().into(),
                vec![a.span.clone().into_option(), b.span.clone().into_option()],
            );
            return;
        }
        if a.minor_version == 0xFFFFFFFF || b.minor_version == 0xFFFFFFFF {
            self.finding_collector.error(
                FindingId::SomeIpServiceInstanceDuplicate,
                format!(
                    "Multiple SOME/IP service instance mappings for service_id={}, major_version={}, instance_id={}. \
                    Only 1 mapping is allowed since a mapping with minor_version=`0xFFFFFFFF` exists.",
                    a.service_id, a.major_version, a.instance_id
                ),
                "Multiple definitions for SOME/IP service instance with a minor_version=`0xFFFFFFFF` specified".to_string().into(),
                vec![a.span.clone().into_option(), b.span.clone().into_option()],
            );
            return;
        }
        let mode_a = self.resolve_mode(a);
        let mode_b = self.resolve_mode(b);

        match (mode_a, mode_b) {
            (
                SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION,
                SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION,
            ) => {
                // Only a conflict if 1 of the blocks has minor_version=0xFFFFFFFF or blocks have identical minor_version, checked above
            }
            (SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION, SdMode::SD_MODE_MINIMUM_MINOR_VERSION) => {
                // Also a conflict if 1 of the blocks has minor_version=0xFFFFFFFF, checked above
                if a.minor_version >= b.minor_version {
                    self.finding_collector.error(
                        FindingId::SomeIpServiceInstanceDuplicate,
                        format!(
                            "Conflicting SOME/IP service instance mapping for service_id={}, major_version={}, instance_id={}. \
                            Mapping with minor_version={} and sd_mode=EXACT_OR_ANY_MINOR_VERSION conflicts with \
                            mapping with minor_version={} and sd_mode=MINIMUM_MINOR_VERSION.",
                            a.service_id, a.major_version, a.instance_id, a.minor_version, b.minor_version
                        ),
                        "Conflicting mappings for SOME/IP service instance".to_string().into(),
                        vec![a.span.clone().into_option(), b.span.clone().into_option()],
                    );
                }
            }
            (SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION, SdMode::SD_MODE_UNKNOWN) => {
                if a.minor_version >= b.minor_version {
                    self.report_potential_default_mode_conflict(a, b);
                }
            }
            (SdMode::SD_MODE_MINIMUM_MINOR_VERSION, SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION) => {
                if a.minor_version <= b.minor_version {
                    self.finding_collector.error(
                        FindingId::SomeIpServiceInstanceDuplicate,
                        format!(
                            "Conflicting SOME/IP service instance mapping for service_id={}, major_version={}, instance_id={}. \
                            Mapping with minor_version={} and sd_mode=EXACT_OR_ANY_MINOR_VERSION conflicts with \
                            mapping with minor_version={} and sd_mode=MINIMUM_MINOR_VERSION.",
                            b.service_id, b.major_version, b.instance_id, b.minor_version, a.minor_version
                        ),
                        "Conflicting mappings for SOME/IP service instance".to_string().into(),
                        vec![a.span.clone().into_option(), b.span.clone().into_option()],
                    );
                }
            }
            (SdMode::SD_MODE_MINIMUM_MINOR_VERSION, SdMode::SD_MODE_MINIMUM_MINOR_VERSION) => {
                self.finding_collector.error(
                    FindingId::SomeIpServiceInstanceDuplicate,
                    format!(
                        "Multiple SOME/IP service instance mappings for service_id={}, major_version={}, instance_id={}. \
                        Only 1 mapping is allowed since sd_mode=SD_MODE_MINIMUM_MINOR_VERSION.",
                        a.service_id, a.major_version, a.instance_id
                    ),
                    "Multiple definitions for SOME/IP service instance with sd_mode=MINIMUM_MINOR_VERSION specified".to_string().into(),
                    vec![a.span.clone().into_option(), b.span.clone().into_option()],
                );
            }
            (SdMode::SD_MODE_MINIMUM_MINOR_VERSION, SdMode::SD_MODE_UNKNOWN) => {
                if a.minor_version <= b.minor_version {
                    self.finding_collector.error(
                        FindingId::SomeIpServiceInstanceDuplicate,
                        format!(
                            "Conflicting SOME/IP service instance mapping for service_id={}, major_version={}, instance_id={}. \
                            Mapping with minor_version={} and sd_mode=MINIMUM_MINOR_VERSION conflicts with \
                            mapping with minor_version={}.",
                            a.service_id, a.major_version, a.instance_id, a.minor_version, b.minor_version
                        ),
                        "Conflicting mappings for SOME/IP service instance".to_string().into(),
                        vec![a.span.clone().into_option(), b.span.clone().into_option()],
                    );
                } else {
                    self.report_potential_default_mode_conflict(a, b);
                }
            }
            (SdMode::SD_MODE_UNKNOWN, SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION) => {
                if b.minor_version >= a.minor_version {
                    self.report_potential_default_mode_conflict(b, a);
                }
            }
            (SdMode::SD_MODE_UNKNOWN, SdMode::SD_MODE_MINIMUM_MINOR_VERSION) => {
                if b.minor_version <= a.minor_version {
                    self.finding_collector.error(
                        FindingId::SomeIpServiceInstanceDuplicate,
                        format!(
                            "Conflicting SOME/IP service instance mapping for service_id={}, major_version={}, instance_id={}. \
                            Mapping with minor_version={} and sd_mode=MINIMUM_MINOR_VERSION conflicts with \
                            mapping with minor_version={}.",
                            b.service_id, b.major_version, b.instance_id, b.minor_version, a.minor_version
                        ),
                        "Conflicting definitions for SOME/IP service instance".to_string().into(),
                        vec![a.span.clone().into_option(), b.span.clone().into_option()],
                    );
                } else {
                    self.report_potential_default_mode_conflict(b, a);
                }
            }
            (SdMode::SD_MODE_UNKNOWN, SdMode::SD_MODE_UNKNOWN) => {
                self.report_potential_default_mode_conflict(a, b);
            }
        }
    }

    fn report_potential_default_mode_conflict(&mut self, a: &SomeIpToSdv, b: &SomeIpToSdv) {
        self.finding_collector.warn(
            FindingId::SomeIpServiceInstanceDefaultSdModeMustNotBeMinimum,
            format!(
                "SOME/IP service instance definition for service_id={}, major_version={}, instance_id={} \
                might conflict if the broker's default sd_mode is MINIMUM_MINOR_VERSION. \
                Conflicting minor versions: {} and {}. \
                Note: This config requires that the broker's default sd_mode is not MINIMUM_MINOR_VERSION.",
                a.service_id, a.major_version, a.instance_id, a.minor_version, b.minor_version
            ),
            "Broker's default sd_mode must not be set to MINIMUM_MINOR_VERSION".to_string().into(),
            vec![a.span.clone().into_option(), b.span.clone().into_option()],
        );
    }

    fn resolve_mode(&self, block: &SomeIpToSdv) -> SdMode {
        block.sd_mode.as_ref().and_then(|e| e.enum_value().ok()).unwrap_or(SdMode::SD_MODE_UNKNOWN)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FindingSeverity;
    use crate::context_condition::ContextCondition;
    use vsidl_v1::syntax::VsidlEntry;
    use vsidl_v1_common::Catalog;

    fn create_test_block(
        service_id: u32,
        major_version: u32,
        minor_version: u32,
        instance_id: u32,
        sd_mode: Option<SdMode>,
    ) -> SomeIpToSdv {
        let mut block = SomeIpToSdv::new();
        block.service_id = service_id;
        block.service_id_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        block.major_version = major_version;
        block.major_version_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        block.minor_version = minor_version;
        block.minor_version_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        block.instance_id = instance_id;
        block.instance_id_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        if let Some(mode) = sd_mode {
            block.sd_mode = Some(protobuf::EnumOrUnknown::new(mode));
            block.sd_mode_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        }
        block.span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        block
    }

    #[test]
    fn test_different_services_are_valid() {
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.someip_to_sdv.push(create_test_block(1, 1, 1, 1, None));
        vsidl_entry.someip_to_sdv.push(create_test_block(2, 1, 1, 1, None));

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut checker = SomeIpServiceInstanceUnique::default();
        checker.check_catalog(&catalog);
        assert!(checker.is_ok());
        assert!(!checker.has_findings());
    }

    #[test]
    fn test_exact_mode_different_minor_is_valid() {
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.someip_to_sdv.push(create_test_block(
            1,
            1,
            1,
            1,
            Some(SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION),
        ));
        vsidl_entry.someip_to_sdv.push(create_test_block(
            1,
            1,
            2,
            1,
            Some(SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION),
        ));

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut checker = SomeIpServiceInstanceUnique::default();
        checker.check_catalog(&catalog);
        assert!(checker.is_ok());
        assert!(!checker.has_findings());
    }

    #[test]
    fn test_unspecified_mode_different_minor_warns() {
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.someip_to_sdv.push(create_test_block(1, 1, 1, 1, None));
        vsidl_entry.someip_to_sdv.push(create_test_block(1, 1, 2, 1, None));

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut checker = SomeIpServiceInstanceUnique::default();
        checker.check_catalog(&catalog);
        assert!(checker.is_ok()); // Warnings don't make it fail (is_ok is true for warnings)
        assert!(checker.has_findings());
        assert!(checker.any_finding_contains(
            FindingSeverity::Warn,
            "might conflict if the broker's default sd_mode is MINIMUM_MINOR_VERSION"
        ));
    }

    #[test]
    fn test_duplicate_exact_mode_errors() {
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.someip_to_sdv.push(create_test_block(
            1,
            1,
            1,
            1,
            Some(SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION),
        ));
        vsidl_entry.someip_to_sdv.push(create_test_block(
            1,
            1,
            1,
            1,
            Some(SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION),
        ));

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut checker = SomeIpServiceInstanceUnique::default();
        checker.check_catalog(&catalog);
        assert!(checker.is_err());
        assert!(checker.any_finding_contains(
            FindingSeverity::Error,
            "Duplicate SOME/IP service instance mapping"
        ));
    }

    #[test]
    fn test_duplicate_unspecified_mode_errors() {
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.someip_to_sdv.push(create_test_block(1, 1, 1, 1, None));
        vsidl_entry.someip_to_sdv.push(create_test_block(1, 1, 1, 1, None));

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut checker = SomeIpServiceInstanceUnique::default();
        checker.check_catalog(&catalog);
        assert!(checker.is_err());
        assert!(checker.any_finding_contains(
            FindingSeverity::Error,
            "Duplicate SOME/IP service instance mapping"
        ));
    }

    #[test]
    fn test_conflict_minimum_mode_errors() {
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.someip_to_sdv.push(create_test_block(
            1,
            1,
            1,
            1,
            Some(SdMode::SD_MODE_MINIMUM_MINOR_VERSION),
        ));
        vsidl_entry.someip_to_sdv.push(create_test_block(
            1,
            1,
            2,
            1,
            Some(SdMode::SD_MODE_MINIMUM_MINOR_VERSION),
        ));

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut checker = SomeIpServiceInstanceUnique::default();
        checker.check_catalog(&catalog);
        assert!(checker.is_err());
        assert!(checker.any_finding_contains(
            FindingSeverity::Error,
            "Multiple SOME/IP service instance mappings"
        ));
    }

    #[test]
    fn test_conflict_mixed_mode_overlap_errors() {
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.someip_to_sdv.push(create_test_block(
            1,
            1,
            3,
            1,
            Some(SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION),
        ));
        vsidl_entry.someip_to_sdv.push(create_test_block(
            1,
            1,
            2,
            1,
            Some(SdMode::SD_MODE_MINIMUM_MINOR_VERSION),
        ));

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut checker = SomeIpServiceInstanceUnique::default();
        checker.check_catalog(&catalog);
        assert!(checker.is_err());
        assert!(checker.any_finding_contains(
            FindingSeverity::Error,
            "Conflicting SOME/IP service instance mapping"
        ));
    }

    #[test]
    fn test_mixed_mode_no_overlap_is_valid() {
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.someip_to_sdv.push(create_test_block(
            1,
            1,
            1,
            1,
            Some(SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION),
        ));
        vsidl_entry.someip_to_sdv.push(create_test_block(
            1,
            1,
            2,
            1,
            Some(SdMode::SD_MODE_MINIMUM_MINOR_VERSION),
        ));

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut checker = SomeIpServiceInstanceUnique::default();
        checker.check_catalog(&catalog);
        assert!(checker.is_ok());
        assert!(!checker.has_findings());
    }

    #[test]
    fn test_any_minor_version_conflict_errors() {
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.someip_to_sdv.push(create_test_block(
            1,
            1,
            0xFFFFFFFF,
            1,
            Some(SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION),
        ));
        vsidl_entry.someip_to_sdv.push(create_test_block(
            1,
            1,
            1,
            1,
            Some(SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION),
        ));

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut checker = SomeIpServiceInstanceUnique::default();
        checker.check_catalog(&catalog);
        assert!(checker.is_err());
        assert!(checker.any_finding_contains(
            FindingSeverity::Error,
            "Multiple SOME/IP service instance mappings"
        ));
    }

    #[test]
    fn test_any_minor_invalid_in_minimum_mode_errors() {
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.someip_to_sdv.push(create_test_block(
            1,
            1,
            0xFFFFFFFF,
            1,
            Some(SdMode::SD_MODE_MINIMUM_MINOR_VERSION),
        ));

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut checker = SomeIpServiceInstanceUnique::default();
        checker.check_catalog(&catalog);
        assert!(checker.is_err());
        assert!(checker.any_finding_contains(
            FindingSeverity::Error,
            "has minor_version=0xFFFFFFFF (ANY), which is invalid when sd_mode is MINIMUM_MINOR_VERSION"
        ));
    }

    #[test]
    fn test_any_minor_unspecified_mode_warns() {
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.someip_to_sdv.push(create_test_block(1, 1, 0xFFFFFFFF, 1, None));

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut checker = SomeIpServiceInstanceUnique::default();
        checker.check_catalog(&catalog);
        assert!(checker.is_ok());
        assert!(checker.has_findings());
        assert!(checker.any_finding_contains(
            FindingSeverity::Warn,
            "requires that the broker's default sd_mode is EXACT_OR_ANY_MINOR_VERSION"
        ));
    }
}
