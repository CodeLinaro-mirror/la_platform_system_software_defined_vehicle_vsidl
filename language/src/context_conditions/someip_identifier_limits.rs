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
use protobuf::MessageField;
use vsidl_v1::id_mapping::sdv_to_some_ip::channel_to_some_ip_mapping::SomeIpServiceInstance;
use vsidl_v1::id_mapping::sdv_to_some_ip::topic_to_some_ip_mapping::{
    FireAndForgetMethod, SomeIpEvent as SomeIpEventV2,
};
use vsidl_v1::id_mapping::some_ip_to_sdv::EventSource;
use vsidl_v1::id_mapping::{MethodMapping, SomeIpToSdv};
use vsidl_v1_common::visitors::visitor::VsidlVisitor;

#[derive(Debug, Default)]
pub struct SomeIpIdentifierLimits {
    finding_collector: FindingCollector,
}

impl_context_condition!(SomeIpIdentifierLimits);

impl SomeIpIdentifierLimits {
    fn check_limit(
        &mut self,
        value: u32,
        limit: u32,
        span: &MessageField<vsidl_v1::span::Span>,
        name: &str,
        field_name: &str,
    ) {
        if value > limit {
            let limit_str = if limit == 0xFF { "8" } else { "16" };
            self.finding_collector.error(
                FindingId::SomeIpIdentifierLimit,
                format!(
                    "SOME/IP {} {} exceeds the limit of {}-bit. Value was {}",
                    name, field_name, limit_str, value
                ),
                format!("Exceeds the {}-bit SOME/IP limit", limit_str).into(),
                vec![span.clone().into_option()],
            );
        }
    }
}

impl VsidlVisitor for SomeIpIdentifierLimits {
    fn start_visit_someip_to_sdv(&mut self, node: &SomeIpToSdv) {
        self.check_limit(node.service_id, 0xFFFF, &node.service_id_span, "service", "service_id");
        self.check_limit(
            node.major_version,
            0xFF,
            &node.major_version_span,
            "service",
            "major_version",
        );
        self.check_limit(
            node.instance_id,
            0xFFFF,
            &node.instance_id_span,
            "service",
            "instance_id",
        );
    }

    fn start_visit_someip_event_source(&mut self, node: &EventSource) {
        self.check_limit(node.group_id, 0xFFFF, &node.group_id_span, "event", "group_id");
        self.check_limit(node.event_id, 0xFFFF, &node.event_id_span, "event", "event_id");
    }

    fn start_visit_someip_method_mapping(&mut self, node: &MethodMapping) {
        self.check_limit(node.id, 0xFFFF, &node.id_span, "method", "id");
    }

    fn start_visit_someip_event_v2(&mut self, node: &SomeIpEventV2) {
        self.check_limit(node.service_id, 0xFFFF, &node.service_id_span, "event", "service_id");
        self.check_limit(
            node.major_version,
            0xFF,
            &node.major_version_span,
            "event",
            "major_version",
        );
        self.check_limit(node.instance_id, 0xFFFF, &node.instance_id_span, "event", "instance_id");
        self.check_limit(node.group_id, 0xFFFF, &node.group_id_span, "event", "group_id");
        self.check_limit(node.event_id, 0xFFFF, &node.event_id_span, "event", "event_id");
    }

    fn start_visit_someip_fire_and_forget_method(&mut self, node: &FireAndForgetMethod) {
        self.check_limit(
            node.service_id,
            0xFFFF,
            &node.service_id_span,
            "fire_and_forget_method",
            "service_id",
        );
        self.check_limit(
            node.major_version,
            0xFF,
            &node.major_version_span,
            "fire_and_forget_method",
            "major_version",
        );
        self.check_limit(
            node.instance_id,
            0xFFFF,
            &node.instance_id_span,
            "fire_and_forget_method",
            "instance_id",
        );
        self.check_limit(
            node.method_id,
            0xFFFF,
            &node.method_id_span,
            "fire_and_forget_method",
            "method_id",
        );
    }

    fn start_visit_someip_service_instance(&mut self, node: &SomeIpServiceInstance) {
        self.check_limit(
            node.service_id,
            0xFFFF,
            &node.service_id_span,
            "service_instance",
            "service_id",
        );
        self.check_limit(
            node.major_version,
            0xFF,
            &node.major_version_span,
            "service_instance",
            "major_version",
        );
        self.check_limit(
            node.instance_id,
            0xFFFF,
            &node.instance_id_span,
            "service_instance",
            "instance_id",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FindingSeverity;
    use crate::context_condition::ContextCondition;
    use vsidl_v1::id_mapping::SdvToSomeIp;
    use vsidl_v1::id_mapping::sdv_to_some_ip::{ChannelToSomeIpMapping, TopicToSomeIpMapping};
    use vsidl_v1::id_mapping::some_ip_to_sdv::EventMapping;
    use vsidl_v1::syntax::VsidlEntry;
    use vsidl_v1_common::Catalog;

    #[test]
    fn test_valid_ids() {
        let mut vsidl_entry = VsidlEntry::new();
        let mut someip_to_sdv = SomeIpToSdv::new();
        someip_to_sdv.service_id = 0xFFFF;
        someip_to_sdv.service_id_span =
            protobuf::MessageField::some(vsidl_v1::span::Span::default());
        someip_to_sdv.major_version = 0xFF;
        someip_to_sdv.major_version_span =
            protobuf::MessageField::some(vsidl_v1::span::Span::default());
        someip_to_sdv.instance_id = 0xFFFF;
        someip_to_sdv.instance_id_span =
            protobuf::MessageField::some(vsidl_v1::span::Span::default());
        vsidl_entry.someip_to_sdv.push(someip_to_sdv);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = SomeIpIdentifierLimits::default();
        check.check_catalog(&catalog);
        assert!(check.is_ok());
    }

    #[test]
    fn test_invalid_someip_to_sdv_service_id() {
        let mut vsidl_entry = VsidlEntry::new();
        let mut someip_to_sdv = SomeIpToSdv::new();
        someip_to_sdv.service_id = 0x10000;
        someip_to_sdv.service_id_span =
            protobuf::MessageField::some(vsidl_v1::span::Span::default());
        vsidl_entry.someip_to_sdv.push(someip_to_sdv);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = SomeIpIdentifierLimits::default();
        check.check_catalog(&catalog);
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP service service_id exceeds the limit of 16-bit"
        ));
    }

    #[test]
    fn test_invalid_someip_to_sdv_major_version() {
        let mut vsidl_entry = VsidlEntry::new();
        let mut someip_to_sdv = SomeIpToSdv::new();
        someip_to_sdv.major_version = 0x100;
        someip_to_sdv.major_version_span =
            protobuf::MessageField::some(vsidl_v1::span::Span::default());
        vsidl_entry.someip_to_sdv.push(someip_to_sdv);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = SomeIpIdentifierLimits::default();
        check.check_catalog(&catalog);
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP service major_version exceeds the limit of 8-bit"
        ));
    }

    #[test]
    fn test_invalid_someip_to_sdv_instance_id() {
        let mut vsidl_entry = VsidlEntry::new();
        let mut someip_to_sdv = SomeIpToSdv::new();
        someip_to_sdv.instance_id = 0x10000;
        someip_to_sdv.instance_id_span =
            protobuf::MessageField::some(vsidl_v1::span::Span::default());
        vsidl_entry.someip_to_sdv.push(someip_to_sdv);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = SomeIpIdentifierLimits::default();
        check.check_catalog(&catalog);
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP service instance_id exceeds the limit of 16-bit"
        ));
    }

    #[test]
    fn test_invalid_event_source_ids() {
        let mut vsidl_entry = VsidlEntry::new();
        let mut someip_to_sdv = SomeIpToSdv::new();
        let mut event_mapping = EventMapping::new();
        let mut event_source = EventSource::new();
        event_source.group_id = 0x10000;
        event_source.group_id_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        event_source.event_id = 0x10000;
        event_source.event_id_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        event_mapping.source = protobuf::MessageField::some(event_source);
        someip_to_sdv.event.push(event_mapping);
        vsidl_entry.someip_to_sdv.push(someip_to_sdv);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = SomeIpIdentifierLimits::default();
        check.check_catalog(&catalog);
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP event group_id exceeds the limit of 16-bit"
        ));
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP event event_id exceeds the limit of 16-bit"
        ));
    }

    #[test]
    fn test_invalid_method_mapping_id() {
        let mut vsidl_entry = VsidlEntry::new();
        let mut someip_to_sdv = SomeIpToSdv::new();
        let mut rpc_mapping = vsidl_v1::id_mapping::some_ip_to_sdv::RpcMapping::new();
        let mut method_mapping = MethodMapping::new();
        method_mapping.id = 0x10000;
        method_mapping.id_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        rpc_mapping.method.push(method_mapping);
        someip_to_sdv.server.push(rpc_mapping);
        vsidl_entry.someip_to_sdv.push(someip_to_sdv);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = SomeIpIdentifierLimits::default();
        check.check_catalog(&catalog);
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP method id exceeds the limit of 16-bit"
        ));
    }

    #[test]
    fn test_invalid_sdv_to_someip_event_ids() {
        let mut vsidl_entry = VsidlEntry::new();
        let mut sdv_to_someip = SdvToSomeIp::new();
        let mut topic_mapping = TopicToSomeIpMapping::new();
        let mut someip_event = SomeIpEventV2::new();
        someip_event.service_id = 0x10000;
        someip_event.service_id_span =
            protobuf::MessageField::some(vsidl_v1::span::Span::default());
        someip_event.major_version = 0x100;
        someip_event.major_version_span =
            protobuf::MessageField::some(vsidl_v1::span::Span::default());
        someip_event.instance_id = 0x10000;
        someip_event.instance_id_span =
            protobuf::MessageField::some(vsidl_v1::span::Span::default());
        someip_event.group_id = 0x10000;
        someip_event.group_id_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        someip_event.event_id = 0x10000;
        someip_event.event_id_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        topic_mapping.event = protobuf::MessageField::some(someip_event);
        sdv_to_someip.subscriber.push(topic_mapping);
        vsidl_entry.sdv_to_someip.push(sdv_to_someip);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = SomeIpIdentifierLimits::default();
        check.check_catalog(&catalog);
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP event service_id exceeds the limit of 16-bit"
        ));
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP event major_version exceeds the limit of 8-bit"
        ));
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP event instance_id exceeds the limit of 16-bit"
        ));
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP event group_id exceeds the limit of 16-bit"
        ));
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP event event_id exceeds the limit of 16-bit"
        ));
    }

    #[test]
    fn test_invalid_sdv_to_someip_ff_method_ids() {
        let mut vsidl_entry = VsidlEntry::new();
        let mut sdv_to_someip = SdvToSomeIp::new();
        let mut topic_mapping = TopicToSomeIpMapping::new();
        let mut ff_method = FireAndForgetMethod::new();
        ff_method.service_id = 0x10000;
        ff_method.service_id_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        ff_method.major_version = 0x100;
        ff_method.major_version_span =
            protobuf::MessageField::some(vsidl_v1::span::Span::default());
        ff_method.instance_id = 0x10000;
        ff_method.instance_id_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        ff_method.method_id = 0x10000;
        ff_method.method_id_span = protobuf::MessageField::some(vsidl_v1::span::Span::default());
        topic_mapping.ff_trigger.push(ff_method);
        sdv_to_someip.subscriber.push(topic_mapping);
        vsidl_entry.sdv_to_someip.push(sdv_to_someip);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = SomeIpIdentifierLimits::default();
        check.check_catalog(&catalog);
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP fire_and_forget_method service_id exceeds the limit of 16-bit"
        ));
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP fire_and_forget_method major_version exceeds the limit of 8-bit"
        ));
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP fire_and_forget_method instance_id exceeds the limit of 16-bit"
        ));
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP fire_and_forget_method method_id exceeds the limit of 16-bit"
        ));
    }

    #[test]
    fn test_invalid_sdv_to_someip_service_instance_ids() {
        let mut vsidl_entry = VsidlEntry::new();
        let mut sdv_to_someip = SdvToSomeIp::new();
        let mut channel_mapping = ChannelToSomeIpMapping::new();
        let mut service_instance = SomeIpServiceInstance::new();
        service_instance.service_id = 0x10000;
        service_instance.service_id_span =
            protobuf::MessageField::some(vsidl_v1::span::Span::default());
        service_instance.major_version = 0x100;
        service_instance.major_version_span =
            protobuf::MessageField::some(vsidl_v1::span::Span::default());
        service_instance.instance_id = 0x10000;
        service_instance.instance_id_span =
            protobuf::MessageField::some(vsidl_v1::span::Span::default());
        channel_mapping.service_instance = protobuf::MessageField::some(service_instance);
        sdv_to_someip.client.push(channel_mapping);
        vsidl_entry.sdv_to_someip.push(sdv_to_someip);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut check = SomeIpIdentifierLimits::default();
        check.check_catalog(&catalog);
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP service_instance service_id exceeds the limit of 16-bit"
        ));
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP service_instance major_version exceeds the limit of 8-bit"
        ));
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "SOME/IP service_instance instance_id exceeds the limit of 16-bit"
        ));
    }
}
