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

use crate::shadow_workspace::ShadowWorkspace;
use protobuf::MessageField;
use std::collections::HashMap;
use vsidl_v1::someip::SomeIpMapping;
use vsidl_v1::someip::some_ip_mapping::sdv_type_mapping::{
    PublicationMapping as SomeIpPublicationMapping,
    RpcInterfaceMapping as SomeIpRpcInterfaceMapping,
    publication_mapping::TopicMapping as SomeIpTopicMapping,
    rpc_interface_mapping::RpcChannelMapping as SomeIpRpcChannelMapping,
};
use vsidl_v1::someip::some_ip_mapping::{
    SdvTypeMapping as SomeIpSdvTypeMapping,
    sdv_type_mapping::ServiceOrientedMapping as SomeIpServiceOrientedMapping,
};
use vsidl_v1::someip::some_ip_mapping::{
    SomeIpInstanceMapping, SomeIpServiceMapping,
    some_ip_instance_implementation::{
        RpcInterface as SomeIpRpcInterface, event::GroupEventPart as SomeIpGroupEventPart,
        event::SimpleEvent as SomeIpSimpleEvent,
    },
    some_ip_instance_mapping::SdvTopicParameters,
};
use vsidl_v1::span::Span;
use vsidl_v1::syntax::apex::ServiceBundleManifest;
use vsidl_v1::syntax::host::Vm;
use vsidl_v1::syntax::host::vm::orchestration::{OrchestrationGroup, OrchestrationState};
use vsidl_v1::syntax::host::vm::service_bundle_instance::Health;
use vsidl_v1::syntax::host::vm::service_bundle_instance::InstanceOrchestration;
use vsidl_v1::syntax::host::vm::service_bundle_instance::QualityOfService;
use vsidl_v1::syntax::host::vm::service_bundle_instance::instance_orchestration::OrchestrationState as InstanceOrchestrationState;
use vsidl_v1::syntax::host::vm::service_bundle_instance::quality_of_service::QualityOfServiceConfig;
use vsidl_v1::syntax::host::vm::{
    GroupsStates, InstancesStates, Orchestration, ServiceBundleInstance,
};
use vsidl_v1::syntax::service_bundle::{Client, Publisher, Server, Subscriber};
use vsidl_v1::syntax::{
    Apex, BuildConfiguration, Host, Metadata, Resource, ServiceBundle, VsidlEntry,
};
use vsidl_v1_parser::Catalog;
use vsidl_v1_parser::visitors::visitor_mut::VsidlVisitorMut;

/// A visitor that post-processes AST nodes to translate file paths within `Span` objects.
///
/// When the parser runs against a `ShadowWorkspace`, the resulting `Span` locations
/// point to temporary files in the shadow directory. This struct traverses the AST
/// and maps those temporary paths back to their original source locations.
///
/// This ensures that error messages, "go-to-definition" features, and other IDE
/// integrations report paths that the user recognizes and can edit.
#[derive(Default)]
pub(crate) struct SpanSourceRemapper<'a> {
    /// The workspace used to perform the path translation. If `None`, no
    /// transformations are applied.
    pub(crate) shadow_workspace: Option<&'a ShadowWorkspace>,
}

impl<'a> SpanSourceRemapper<'a> {
    fn update_message_field_span(&self, span: &mut MessageField<Span>) {
        if let Some(span) = span.as_mut() {
            if let Some(shadow) = self.shadow_workspace {
                span.file_path = shadow.map_to_source(&span.file_path);
            }
        }
    }

    fn update_spans(&self, spans: &mut Vec<Span>) {
        if let Some(shadow) = self.shadow_workspace {
            for span in spans {
                span.file_path = shadow.map_to_source(&span.file_path);
            }
        }
    }

    fn update_map_spans(&self, spans: &mut HashMap<u32, Span>) {
        if let Some(shadow) = self.shadow_workspace {
            for span in spans.values_mut() {
                span.file_path = shadow.map_to_source(&span.file_path);
            }
        }
    }
}

impl<'a> VsidlVisitorMut for SpanSourceRemapper<'a> {
    fn start_visit_catalog(&mut self, catalog: &mut Catalog) {
        if let Some(shadow) = self.shadow_workspace {
            for desc in &mut catalog.proto_descriptors {
                let folder_str = desc.0.folder.to_str().expect("Path contains invalid UTF-8");
                desc.0.folder = shadow.map_to_source(folder_str).into();
            }
        }
    }

    fn start_visit_vsidl_entry(&mut self, node: &mut VsidlEntry) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.package_span);
    }

    fn start_visit_service_bundle(&mut self, node: &mut ServiceBundle) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.name_span);
        self.update_message_field_span(&mut node.register_reflection_metadata_span);
    }

    fn start_visit_publisher(&mut self, node: &mut Publisher) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.message_span);
        self.update_spans(&mut node.channel_span);
        self.update_spans(&mut node.topic_span);
        self.update_message_field_span(&mut node.capacity_span);
        self.update_message_field_span(&mut node.service_unit_name_span);
    }

    fn start_visit_subscriber(&mut self, node: &mut Subscriber) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.message_span);
        self.update_spans(&mut node.channel_span);
        self.update_spans(&mut node.topic_span);
    }

    fn start_visit_server(&mut self, node: &mut Server) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.service_span);
        self.update_message_field_span(&mut node.channel_span);
        self.update_message_field_span(&mut node.service_unit_name_span);
    }

    fn start_visit_client(&mut self, node: &mut Client) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.service_span);
        self.update_message_field_span(&mut node.channel_span);
    }

    fn start_visit_build_cfg(&mut self, node: &mut BuildConfiguration) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.target_name_span);
        self.update_message_field_span(&mut node.skip_codegen_span);
    }

    fn start_visit_someip_mapping(&mut self, node: &mut SomeIpMapping) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.someip_service_mapping_span);
        self.update_message_field_span(&mut node.sdv_type_mapping_span);
    }

    fn start_visit_someip_sdv_type_mapping(&mut self, node: &mut SomeIpSdvTypeMapping) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.unit_type_span);
        self.update_message_field_span(&mut node.someip_service_id_span);
        self.update_message_field_span(&mut node.version_major_span);
        self.update_message_field_span(&mut node.version_minor_span);
        self.update_message_field_span(&mut node.offered_interface_span);
        self.update_message_field_span(&mut node.offered_topic_span);
        self.update_spans(&mut node.service_unit_mapping_span);
        self.update_message_field_span(&mut node.service_oriented_mapping_span);
    }

    fn start_visit_someip_topic(
        &mut self,
        node: &mut vsidl_v1::someip::some_ip_mapping::sdv_type_mapping::Topic,
    ) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.type_definition_span);
        self.update_message_field_span(&mut node.simple_mapping_span);
        self.update_message_field_span(&mut node.someip_ff_methods_span);
        self.update_message_field_span(&mut node.multipub_topic_info_span);
    }

    fn start_visit_someip_service_oriented_mapping(
        &mut self,
        node: &mut SomeIpServiceOrientedMapping,
    ) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.rpc_interface_mapping_span);
        self.update_message_field_span(&mut node.publication_mapping_span);
    }

    fn start_visit_someip_service_mapping(&mut self, node: &mut SomeIpServiceMapping) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.someip_service_id_span);
        self.update_message_field_span(&mut node.version_major_span);
        self.update_message_field_span(&mut node.version_minor_span);
        self.update_spans(&mut node.instance_span);
        self.update_spans(&mut node.instance_impl_span);
        self.update_message_field_span(&mut node.sd_behavior_span);
    }

    fn start_visit_someip_instance_mapping(&mut self, node: &mut SomeIpInstanceMapping) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.instance_id_span);
        self.update_map_spans(&mut node.sdv_service_unit_parameterization_span);
        self.update_map_spans(&mut node.sdv_topic_parameterization_span);
    }

    fn start_visit_sdv_topic_parameters(&mut self, node: &mut SdvTopicParameters) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.topic_span);
        self.update_message_field_span(&mut node.capacity_span);
    }

    fn start_visit_someip_rpc_interface_mapping(&mut self, node: &mut SomeIpRpcInterfaceMapping) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.offered_interface_span);
        self.update_spans(&mut node.rpc_channel_mapping_span);
    }

    fn start_visit_someip_rpc_channel_mapping(&mut self, node: &mut SomeIpRpcChannelMapping) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.channel_span);
        self.update_message_field_span(&mut node.instance_id_span);
    }

    fn start_visit_someip_publication_mapping(&mut self, node: &mut SomeIpPublicationMapping) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.offered_topic_span);
        self.update_spans(&mut node.topic_mapping_span);
    }

    fn start_visit_someip_topic_mapping(&mut self, node: &mut SomeIpTopicMapping) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.topic_span);
        self.update_message_field_span(&mut node.instance_id_span);
        self.update_spans(&mut node.fire_and_forget_method_span);
    }

    fn start_visit_someip_rpc_interface(&mut self, node: &mut SomeIpRpcInterface) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.sdv_unit_type_span);
        self.update_message_field_span(&mut node.service_unit_span);
        self.update_spans(&mut node.method_span);
    }

    fn start_visit_someip_simple_event(&mut self, node: &mut SomeIpSimpleEvent) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.sdv_unit_type_span);
        self.update_message_field_span(&mut node.service_unit_span);
        self.update_message_field_span(&mut node.type_definition_span);
        self.update_message_field_span(&mut node.message_translation_mode_span);
        self.update_message_field_span(&mut node.topic_span);
    }

    fn start_visit_someip_group_event_part(&mut self, node: &mut SomeIpGroupEventPart) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.sdv_unit_type_span);
        self.update_message_field_span(&mut node.service_unit_span);
        self.update_message_field_span(&mut node.topic_span);
    }

    fn start_visit_apex(&mut self, node: &mut Apex) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.name_span);
    }

    fn start_visit_service_bundle_manifest(&mut self, node: &mut ServiceBundleManifest) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.name_span);
        self.update_message_field_span(&mut node.version_number_span);
        self.update_message_field_span(&mut node.version_name_span);
        self.update_message_field_span(&mut node.log_tag_span);
        self.update_message_field_span(&mut node.native_library_path_span);
    }

    fn start_visit_resource(&mut self, node: &mut Resource) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.src_span);
        self.update_message_field_span(&mut node.dst_span);
    }

    fn start_visit_metadata(&mut self, node: &mut Metadata) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.key_span);
        self.update_message_field_span(&mut node.value_span);
    }

    fn start_visit_host(&mut self, node: &mut Host) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.name_span);
    }

    fn start_visit_vm(&mut self, node: &mut Vm) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.name_span);
    }

    fn start_visit_vm_orchestration(&mut self, node: &mut Orchestration) {
        self.update_message_field_span(&mut node.span);
    }

    fn start_visit_orchestration_group(&mut self, node: &mut OrchestrationGroup) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.name_span);
        self.update_spans(&mut node.subgroup_span);
        self.update_spans(&mut node.subgroup_of_span);
    }

    fn start_visit_orchestration_state(&mut self, node: &mut OrchestrationState) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.condition_span);
    }

    fn start_visit_instances_states(&mut self, node: &mut InstancesStates) {
        self.update_message_field_span(&mut node.span);
        self.update_spans(&mut node.destroy_span);
        self.update_spans(&mut node.start_span);
        self.update_spans(&mut node.create_span);
    }

    fn start_visit_groups_states(&mut self, node: &mut GroupsStates) {
        self.update_message_field_span(&mut node.span);
        self.update_spans(&mut node.destroy_span);
        self.update_spans(&mut node.start_span);
        self.update_spans(&mut node.create_span);
    }

    fn start_visit_instance_orchestration_state(&mut self, node: &mut InstanceOrchestrationState) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.condition_span);
    }

    fn start_visit_service_bundle_instance(&mut self, node: &mut ServiceBundleInstance) {
        self.update_message_field_span(&mut node.span);
        self.update_spans(&mut node.name_span);
        self.update_message_field_span(&mut node.service_bundle_manifest_span);
        self.update_spans(&mut node.group_span);
    }

    fn start_visit_instance_orchestration(&mut self, node: &mut InstanceOrchestration) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.retries_span);
        self.update_spans(&mut node.custom_mode_span);
    }

    fn start_visit_health(&mut self, node: &mut Health) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.initial_delay_ms_span);
        self.update_message_field_span(&mut node.period_ms_span);
        self.update_message_field_span(&mut node.num_periods_span);
        self.update_message_field_span(&mut node.task_duration_ms_span);
    }

    fn start_visit_qos(&mut self, node: &mut QualityOfService) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.topic_span);
        self.update_message_field_span(&mut node.config_span);
    }

    fn start_visit_qos_config(&mut self, node: &mut QualityOfServiceConfig) {
        self.update_message_field_span(&mut node.span);
        self.update_message_field_span(&mut node.qos_period_threshold_ms_span);
        self.update_message_field_span(&mut node.qos_latency_threshold_ms_span);
    }
}
