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
use std::collections::HashSet;
use vsidl_v1::syntax::host::vm::ServiceBundleInstance;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;

#[derive(Debug, Default)]
pub struct QosValid {
    finding_collector: FindingCollector,
}

impl_context_condition!(QosValid);

impl VsidlVisitor for QosValid {
    fn start_visit_service_bundle_instance(&mut self, node: &ServiceBundleInstance) {
        let mut seen_topics = HashSet::new();

        for qos in &node.qos {
            // 1. Topic must be unique per instance
            if !seen_topics.insert(qos.topic.clone()) {
                self.finding_collector.error(
                    FindingId::QosTopicUniquePerInstance,
                    format!(
                        "QoS topic '{}' is defined multiple times for instance{} '{}'.",
                        qos.topic,
                        if node.name.len() > 1 { "s" } else { "" },
                        node.name.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
                    ),
                    Some("Duplicate QoS topic for instance".to_string()),
                    vec![qos.topic_span.clone().into_option()],
                );
            }

            // 2. At least one threshold must be provided
            if match qos.config.as_ref() {
                // If config exists, check if both thresholds are missing
                Some(config) => {
                    config.qos_period_threshold_ms.is_none()
                        && config.qos_latency_threshold_ms.is_none()
                }
                // If config is None, it also counts as "no threshold provided"
                None => true,
            } {
                self.finding_collector.error(
                    FindingId::QosThresholdMandatory,
                    format!(
                        "QoS block for topic '{}' in instance{} '{}' must provide at least one threshold in a config block (qos_period_threshold_ms or qos_latency_threshold_ms).",
                        qos.topic,
                        if node.name.len() > 1 { "s" } else { "" },
                        node.name.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
                    ),
                    Some("qos_period_threshold_ms or qos_latency_threshold_ms must be provided".to_string()),
                    vec![qos.config.as_ref()
                        .and_then(|c| c.span.clone().into_option())
                        // Fallback to the qos block span if config is missing
                        .or_else(|| qos.span.clone().into_option())
                    ],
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
    use vsidl_v1::syntax::host::vm::service_bundle_instance::QualityOfService;
    use vsidl_v1::syntax::host::vm::service_bundle_instance::quality_of_service::QualityOfServiceConfig;
    use vsidl_v1::syntax::{Host, VsidlEntry};
    use vsidl_v1_common::Catalog;

    #[test]
    fn test_qos_topic_duplicate_error() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());

        let mut qos1 = QualityOfService::new();
        qos1.topic = "topic1".to_string();
        qos1.config = protobuf::MessageField::some(QualityOfServiceConfig::new());
        qos1.config.mut_or_insert_default().qos_latency_threshold_ms = Some(10);
        inst.qos.push(qos1);

        let mut qos2 = QualityOfService::new();
        qos2.topic = "topic1".to_string(); // Duplicate
        qos2.config = protobuf::MessageField::some(QualityOfServiceConfig::new());
        qos2.config.mut_or_insert_default().qos_latency_threshold_ms = Some(20);
        inst.qos.push(qos2);

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = QosValid::default();
        check.check_catalog(&catalog);

        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "topic 'topic1' is defined multiple times"
        ));
    }

    #[test]
    fn test_qos_no_threshold_error() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());

        let mut qos = QualityOfService::new();
        qos.topic = "topic1".to_string();
        qos.config = protobuf::MessageField::some(QualityOfServiceConfig::new());
        // No thresholds set
        inst.qos.push(qos);

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = QosValid::default();
        check.check_catalog(&catalog);

        assert!(check.is_err());
        assert!(
            check.any_finding_contains(
                FindingSeverity::Error,
                "must provide at least one threshold"
            )
        );
    }

    #[test]
    fn test_qos_no_config_error() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());

        let mut qos = QualityOfService::new();
        qos.topic = "topic1".to_string();
        // No config set
        inst.qos.push(qos);

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = QosValid::default();
        check.check_catalog(&catalog);

        assert!(check.is_err());
        assert!(
            check.any_finding_contains(
                FindingSeverity::Error,
                "must provide at least one threshold"
            )
        );
    }

    #[test]
    fn test_qos_valid_ok() {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        let mut host = Host::new();
        let mut vm = Vm::new();
        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());

        let mut qos = QualityOfService::new();
        qos.topic = "topic1".to_string();
        let mut config = QualityOfServiceConfig::new();
        config.qos_latency_threshold_ms = Some(50);
        qos.config = protobuf::MessageField::some(config);
        inst.qos.push(qos);

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = QosValid::default();
        check.check_catalog(&catalog);

        assert!(check.is_ok());
    }
}
