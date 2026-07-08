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

use crate::visitor_mut::{CatalogVsidlFile, ProtoFile, VsidlVisitorMut};
use vsidl_v1::annotations::SdvPublication;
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
use vsidl_v1_types::AndroidBpFile;
use vsidl_v1_types::Catalog;

use vsidl_v1::diagnostics_syntax::DiagnosticsDeclaration;
use vsidl_v1::diagnostics_syntax::diagnostics_declaration::routine::Method as DiagnosticsMethod;
use vsidl_v1::diagnostics_syntax::diagnostics_declaration::{
    DataItem, Event, InputOutputControlData, Routine,
};

use vsidl_v1::someip::SomeIpMapping;
use vsidl_v1::someip::some_ip_mapping::sdv_type_mapping::{
    PublicationMapping as SomeIpPublicationMapping, RpcInterface as SomeIpMappingRpcInterface,
    RpcInterfaceMapping as SomeIpRpcInterfaceMapping,
    SdvServiceUnitMapping as SomeIpSdvServiceUnitMapping, ServiceUnitId as SomeIpServiceUnitId,
    SomeIpFFMethod, Topic as SomeIpTopic, publication_mapping::TopicMapping as SomeIpTopicMapping,
    rpc_interface::Method as SomeIpMappingRpcInterfaceMethod,
    rpc_interface_mapping::RpcChannelMapping as SomeIpRpcChannelMapping,
    topic::MultipubTopicInfo as SomeIpMultipubTopicInfo,
    topic::SimpleTopicMapping as SomeIpSimpleTopicMapping,
};
use vsidl_v1::someip::some_ip_mapping::some_ip_instance_implementation::{
    Event as SomeIpEvent, RpcInterface as SomeIpRpcInterface,
    event::GroupEvent as SomeIpGroupEvent, event::GroupEventPart as SomeIpGroupEventPart,
    event::SimpleEvent as SomeIpSimpleEvent,
    rpc_interface::RequestResponseMethod as SomeIpRequestResponseMethod,
};
use vsidl_v1::someip::some_ip_mapping::some_ip_instance_mapping::SdvTopicParameters;
use vsidl_v1::someip::some_ip_mapping::{
    SdvTypeMapping as SomeIpSdvTypeMapping, SomeIpInstanceImplementation, SomeIpInstanceMapping,
    SomeIpServiceMapping, UnitType as SomeIpUnitType,
    sdv_type_mapping::ServiceOrientedMapping as SomeIpServiceOrientedMapping,
};
use vsidl_v1::someip_type::some_ip_type::{SomeIpStruct, some_ip_struct::SomeIpStructField};

// SOME/IP v2
use vsidl_v1::id_mapping::sdv_to_some_ip::channel_to_some_ip_mapping::SomeIpServiceInstance;
use vsidl_v1::id_mapping::sdv_to_some_ip::topic_to_some_ip_mapping::{
    FireAndForgetMethod, SomeIpEvent as SomeIpEventV2,
};
use vsidl_v1::id_mapping::sdv_to_some_ip::{ChannelToSomeIpMapping, TopicToSomeIpMapping};
use vsidl_v1::id_mapping::some_ip_to_sdv::{
    EventMapping, EventSource, Publisher as SomeIpPublisher, RpcMapping, SplittableEvent,
};
use vsidl_v1::id_mapping::{MethodMapping, SdvToSomeIp, SomeIpToSdv};

// VHAL
use vsidl_v1::VehicleAreaConfig::VehicleAreaConfig as VhalVehicleAreaConfig;
use vsidl_v1::VehiclePropConfig::VehiclePropConfig as VhalVehiclePropConfig;
use vsidl_v1::vhal_proxy::VhalMapping;
use vsidl_v1::vhal_proxy::vhal_mapping::{
    AreaMapping as VhalAreaMapping, DataSource as VhalDataSource, DefaultValue as VhalDefaultValue,
    PropertyArea as VhalPropertyArea, VehicleProperty as VhalVehicleProperty,
};

// PROTOBUF
use protobuf::descriptor::descriptor_proto::ReservedRange as ProtoReservedRange;
use protobuf::descriptor::enum_descriptor_proto::EnumReservedRange as ProtoEnumReservedRange;
use protobuf::descriptor::{
    DescriptorProto as ProtoDescriptor, EnumDescriptorProto as ProtoEnumDescriptor,
    EnumOptions as ProtoEnumOptions, EnumValueDescriptorProto as ProtoEnumValueDescriptor,
    EnumValueOptions as ProtoEnumValueOptions, FieldDescriptorProto as ProtoFieldDescriptor,
    FieldOptions as ProtoFieldOptions, FileDescriptorProto as ProtoFileDescriptor,
    MessageOptions as ProtoMessageOptions, MethodDescriptorProto as ProtoMethodDescriptor,
    MethodOptions as ProtoMethodOptions, OneofDescriptorProto as ProtoOneofDescriptor,
    OneofOptions as ProtoOneofOptions, ServiceDescriptorProto as ProtoServiceDescriptor,
    ServiceOptions as ProtoServiceOptions,
};

#[derive(Default)]
pub struct SpanClearVisitor;

impl VsidlVisitorMut for SpanClearVisitor {
    fn start_visit_catalog(&mut self, _catalog: &mut Catalog) {}

    fn start_visit_android_bp_file(&mut self, _android_bp_file: &mut AndroidBpFile) {}

    fn start_visit_proto_file<'a>(&mut self, _node: &mut ProtoFile<'a>) {}

    fn start_visit_file_descriptor_proto(&mut self, node: &mut ProtoFileDescriptor) {
        node.special_fields.clear();
    }

    fn start_visit_catalog_vsidl_file<'a>(&mut self, _node: &mut CatalogVsidlFile<'a>) {}

    fn start_visit_vsidl_entry(&mut self, node: &mut VsidlEntry) {
        node.span.clear();
        node.package_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_service_bundle(&mut self, node: &mut ServiceBundle) {
        node.span.clear();
        node.name_span.clear();
        node.register_reflection_metadata_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_publisher(&mut self, node: &mut Publisher) {
        node.span.clear();
        node.message_span.clear();
        node.service_unit_name_span.clear();
        node.capacity_span.clear();
        node.topic_span.clear();
        node.channel_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_subscriber(&mut self, node: &mut Subscriber) {
        node.span.clear();
        node.message_span.clear();
        node.topic_span.clear();
        node.channel_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_server(&mut self, node: &mut Server) {
        node.span.clear();
        node.service_span.clear();
        node.service_unit_name_span.clear();
        node.channel_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_client(&mut self, node: &mut Client) {
        node.span.clear();
        node.service_span.clear();
        node.channel_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_diagnostics(&mut self, node: &mut DiagnosticsDeclaration) {
        node.special_fields.clear();
    }

    fn start_visit_diagnostics_data_item(&mut self, node: &mut DataItem) {
        node.special_fields.clear();
    }

    fn start_visit_diagnostics_io_control(&mut self, node: &mut InputOutputControlData) {
        node.special_fields.clear();
    }

    fn start_visit_diagnostics_routine(&mut self, node: &mut Routine) {
        node.special_fields.clear();
    }

    fn start_visit_diagnostics_routine_method(&mut self, node: &mut DiagnosticsMethod) {
        node.special_fields.clear();
    }

    fn start_visit_diagnostics_event(&mut self, node: &mut Event) {
        node.special_fields.clear();
    }

    fn start_visit_build_cfg(&mut self, node: &mut BuildConfiguration) {
        node.span.clear();
        node.target_name_span.clear();
        node.skip_codegen_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_apex(&mut self, node: &mut Apex) {
        node.span.clear();
        node.name_span.clear();
        node.prebuilt_etc_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_service_bundle_manifest(&mut self, node: &mut ServiceBundleManifest) {
        node.span.clear();
        node.name_span.clear();
        node.service_bundle_span.clear();
        node.version_number_span.clear();
        node.version_name_span.clear();
        node.log_tag_span.clear();
        node.native_library_span.clear();
        node.native_library_path_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_resource(&mut self, node: &mut Resource) {
        node.span.clear();
        node.src_span.clear();
        node.dst_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_metadata(&mut self, node: &mut Metadata) {
        node.span.clear();
        node.key_span.clear();
        node.value_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_host(&mut self, node: &mut Host) {
        node.span.clear();
        node.name_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_vm(&mut self, node: &mut Vm) {
        node.span.clear();
        node.name_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_vm_orchestration(&mut self, node: &mut Orchestration) {
        node.span.clear();
        node.special_fields.clear();
    }

    fn start_visit_orchestration_group(&mut self, node: &mut OrchestrationGroup) {
        node.span.clear();
        node.name_span.clear();
        node.subgroup_span.clear();
        node.subgroup_of_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_orchestration_state(&mut self, node: &mut OrchestrationState) {
        node.span.clear();
        node.condition_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_groups_states(&mut self, node: &mut GroupsStates) {
        node.span.clear();
        node.destroy_span.clear();
        node.start_span.clear();
        node.create_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_service_bundle_instance(&mut self, node: &mut ServiceBundleInstance) {
        node.span.clear();
        node.service_bundle_manifest_span.clear();
        node.name_span.clear();
        node.group_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_instance_orchestration(&mut self, node: &mut InstanceOrchestration) {
        node.span.clear();
        node.retries_span.clear();
        node.custom_mode_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_instance_orchestration_state(&mut self, node: &mut InstanceOrchestrationState) {
        node.span.clear();
        node.condition_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_instances_states(&mut self, node: &mut InstancesStates) {
        node.span.clear();
        node.destroy_span.clear();
        node.start_span.clear();
        node.create_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_health(&mut self, node: &mut Health) {
        node.span.clear();
        node.initial_delay_ms_span.clear();
        node.period_ms_span.clear();
        node.num_periods_span.clear();
        node.task_duration_ms_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_qos(&mut self, node: &mut QualityOfService) {
        node.span.clear();
        node.topic_span.clear();
        node.config_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_qos_config(&mut self, node: &mut QualityOfServiceConfig) {
        node.span.clear();
        node.qos_period_threshold_ms_span.clear();
        node.qos_latency_threshold_ms_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_mapping(&mut self, node: &mut SomeIpMapping) {
        node.span.clear();
        node.someip_service_mapping_span.clear();
        node.sdv_type_mapping_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_service_mapping(&mut self, node: &mut SomeIpServiceMapping) {
        node.span.clear();
        node.someip_service_id_span.clear();
        node.version_major_span.clear();
        node.version_minor_span.clear();
        node.instance_span.clear();
        node.instance_impl_span.clear();
        node.sd_behavior_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_instance_mapping(&mut self, node: &mut SomeIpInstanceMapping) {
        node.span.clear();
        node.instance_id_span.clear();
        node.sdv_service_unit_parameterization_span.clear();
        node.sdv_topic_parameterization_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_sdv_topic_parameters(&mut self, node: &mut SdvTopicParameters) {
        node.span.clear();
        node.topic_span.clear();
        node.capacity_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_instance_implementation(
        &mut self,
        node: &mut SomeIpInstanceImplementation,
    ) {
        node.span.clear();
        node.offered_interface_span.clear();
        node.offered_event_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_rpc_interface(&mut self, node: &mut SomeIpRpcInterface) {
        node.span.clear();
        node.sdv_unit_type_span.clear();
        node.service_unit_span.clear();
        node.method_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_unit_type(&mut self, node: &mut SomeIpUnitType) {
        node.span.clear();
        node.package_name_span.clear();
        node.service_bundle_name_span.clear();
        node.type_name_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_request_response_method(
        &mut self,
        node: &mut SomeIpRequestResponseMethod,
    ) {
        node.span.clear();
        node.procedure_span.clear();
        node.method_id_span.clear();
        node.request_payload_mapping_span.clear();
        node.response_payload_mapping_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_event(&mut self, node: &mut SomeIpEvent) {
        node.span.clear();
        node.group_id_span.clear();
        node.event_id_span.clear();
        node.simple_event_span.clear();
        node.group_event_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_simple_event(&mut self, node: &mut SomeIpSimpleEvent) {
        node.span.clear();
        node.sdv_unit_type_span.clear();
        node.type_definition_span.clear();
        node.service_unit_span.clear();
        node.message_translation_mode_span.clear();
        node.topic_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_group_event(&mut self, node: &mut SomeIpGroupEvent) {
        node.span.clear();
        node.type_definition_span.clear();
        node.event_part_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_group_event_part(&mut self, node: &mut SomeIpGroupEventPart) {
        node.span.clear();
        node.sdv_unit_type_span.clear();
        node.field_name_mapping_span.clear();
        node.service_unit_span.clear();
        node.topic_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_struct(&mut self, node: &mut SomeIpStruct) {
        node.special_fields.clear();
    }

    fn start_visit_someip_struct_field(&mut self, node: &mut SomeIpStructField) {
        node.special_fields.clear();
    }

    fn start_visit_someip_sdv_type_mapping(&mut self, node: &mut SomeIpSdvTypeMapping) {
        node.span.clear();
        node.unit_type_span.clear();
        node.someip_service_id_span.clear();
        node.version_major_span.clear();
        node.version_minor_span.clear();
        node.offered_interface_span.clear();
        node.offered_topic_span.clear();
        node.service_unit_mapping_span.clear();
        node.service_oriented_mapping_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_type_mapping_rpc_interface(
        &mut self,
        node: &mut SomeIpMappingRpcInterface,
    ) {
        node.span.clear();
        node.method_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_type_mapping_rpc_interface_method(
        &mut self,
        node: &mut SomeIpMappingRpcInterfaceMethod,
    ) {
        node.span.clear();
        node.procedure_span.clear();
        node.method_id_span.clear();
        node.request_payload_mapping_span.clear();
        node.response_payload_mapping_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_topic(&mut self, node: &mut SomeIpTopic) {
        node.span.clear();
        node.type_definition_span.clear();
        node.simple_mapping_span.clear();
        node.someip_ff_methods_span.clear();
        node.multipub_topic_info_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_simple_topic_mapping(&mut self, node: &mut SomeIpSimpleTopicMapping) {
        node.span.clear();
        node.group_id_span.clear();
        node.event_id_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_multipub_topic_info(&mut self, node: &mut SomeIpMultipubTopicInfo) {
        node.span.clear();
        node.someip_instance_id_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_sdv_service_unit_mapping(
        &mut self,
        node: &mut SomeIpSdvServiceUnitMapping,
    ) {
        node.span.clear();
        node.service_unit_id_span.clear();
        node.instance_id_span.clear();
        node.fire_and_forget_method_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_service_unit_id(&mut self, node: &mut SomeIpServiceUnitId) {
        node.span.clear();
        node.vm_name_span.clear();
        node.package_name_span.clear();
        node.service_bundle_name_span.clear();
        node.service_instance_name_span.clear();
        node.service_unit_name_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_ff_method(&mut self, node: &mut SomeIpFFMethod) {
        node.span.clear();
        node.service_id_span.clear();
        node.instance_id_span.clear();
        node.version_major_span.clear();
        node.version_minor_span.clear();
        node.method_id_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_service_oriented_mapping(
        &mut self,
        node: &mut SomeIpServiceOrientedMapping,
    ) {
        node.span.clear();
        node.rpc_interface_mapping_span.clear();
        node.publication_mapping_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_rpc_interface_mapping(&mut self, node: &mut SomeIpRpcInterfaceMapping) {
        node.span.clear();
        node.offered_interface_span.clear();
        node.rpc_channel_mapping_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_rpc_channel_mapping(&mut self, node: &mut SomeIpRpcChannelMapping) {
        node.span.clear();
        node.channel_span.clear();
        node.instance_id_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_publication_mapping(&mut self, node: &mut SomeIpPublicationMapping) {
        node.span.clear();
        node.topic_mapping_span.clear();
        node.offered_topic_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_topic_mapping(&mut self, node: &mut SomeIpTopicMapping) {
        node.span.clear();
        node.topic_span.clear();
        node.instance_id_span.clear();
        node.fire_and_forget_method_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_to_sdv(&mut self, node: &mut SomeIpToSdv) {
        node.span.clear();
        node.service_id_span.clear();
        node.major_version_span.clear();
        node.minor_version_span.clear();
        node.instance_id_span.clear();
        node.sd_mode_span.clear();
        node.event_span.clear();
        node.server_span.clear();
        node.splittable_event_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_event_source(&mut self, node: &mut EventSource) {
        node.span.clear();
        node.group_id_span.clear();
        node.event_id_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_publisher(&mut self, node: &mut SomeIpPublisher) {
        node.span.clear();
        node.message_span.clear();
        node.topic_span.clear();
        node.service_unit_name_span.clear();
        node.capacity_span.clear();
        node.message_mapping_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_event_mapping(&mut self, node: &mut EventMapping) {
        node.span.clear();
        node.source_span.clear();
        node.publisher_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_rpc_mapping(&mut self, node: &mut RpcMapping) {
        node.span.clear();
        node.service_span.clear();
        node.channel_span.clear();
        node.method_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_splittable_event(&mut self, node: &mut SplittableEvent) {
        node.span.clear();
        node.source_span.clear();
        node.event_message_span.clear();
        node.publisher_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_sdv_to_someip(&mut self, node: &mut SdvToSomeIp) {
        node.span.clear();
        node.subscriber_span.clear();
        node.client_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_topic_to_someip_mapping(&mut self, node: &mut TopicToSomeIpMapping) {
        node.span.clear();
        node.message_span.clear();
        node.topic_span.clear();
        node.message_mapping_span.clear();
        node.event_span.clear();
        node.ff_trigger_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_event_v2(&mut self, node: &mut SomeIpEventV2) {
        node.span.clear();
        node.service_id_span.clear();
        node.major_version_span.clear();
        node.minor_version_span.clear();
        node.instance_id_span.clear();
        node.group_id_span.clear();
        node.event_id_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_fire_and_forget_method(&mut self, node: &mut FireAndForgetMethod) {
        node.span.clear();
        node.service_id_span.clear();
        node.major_version_span.clear();
        node.minor_version_span.clear();
        node.instance_id_span.clear();
        node.method_id_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_channel_to_someip_mapping(&mut self, node: &mut ChannelToSomeIpMapping) {
        node.span.clear();
        node.service_span.clear();
        node.channel_span.clear();
        node.service_instance_span.clear();
        node.method_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_service_instance(&mut self, node: &mut SomeIpServiceInstance) {
        node.span.clear();
        node.service_id_span.clear();
        node.major_version_span.clear();
        node.minor_version_span.clear();
        node.instance_id_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_someip_method_mapping(&mut self, node: &mut MethodMapping) {
        node.span.clear();
        node.id_span.clear();
        node.name_span.clear();
        node.service_arg_mapping_span.clear();
        node.service_return_mapping_span.clear();
        node.special_fields.clear();
    }

    fn start_visit_vhal_mapping(&mut self, node: &mut VhalMapping) {
        node.special_fields.clear();
    }

    fn start_visit_vhal_vehicle_property(&mut self, node: &mut VhalVehicleProperty) {
        node.special_fields.clear();
    }

    fn start_visit_vhal_vehicle_prop_config(&mut self, node: &mut VhalVehiclePropConfig) {
        node.special_fields.clear();
    }

    fn start_visit_vhal_default_value(&mut self, node: &mut VhalDefaultValue) {
        node.special_fields.clear();
    }

    fn start_visit_vhal_vehicle_area_config(&mut self, node: &mut VhalVehicleAreaConfig) {
        node.special_fields.clear();
    }

    fn start_visit_vhal_data_source(&mut self, node: &mut VhalDataSource) {
        node.special_fields.clear();
    }

    fn start_visit_vhal_area_mapping(&mut self, node: &mut VhalAreaMapping) {
        node.special_fields.clear();
    }

    fn start_visit_vhal_property_area(&mut self, node: &mut VhalPropertyArea) {
        node.special_fields.clear();
    }

    fn start_visit_proto_descriptor(&mut self, node: &mut ProtoDescriptor) {
        node.special_fields.clear();
    }

    fn start_visit_sdv_publication(&mut self, node: &mut SdvPublication) {
        node.special_fields.clear();
    }

    fn start_visit_proto_field_descriptor(&mut self, node: &mut ProtoFieldDescriptor) {
        node.special_fields.clear();
    }

    fn start_visit_proto_field_options(&mut self, node: &mut ProtoFieldOptions) {
        node.special_fields.clear();
    }

    fn start_visit_proto_enum_descriptor(&mut self, node: &mut ProtoEnumDescriptor) {
        node.special_fields.clear();
    }

    fn start_visit_proto_enum_options(&mut self, node: &mut ProtoEnumOptions) {
        node.special_fields.clear();
    }

    fn start_visit_proto_enum_reserved_range(&mut self, node: &mut ProtoEnumReservedRange) {
        node.special_fields.clear();
    }

    fn start_visit_proto_enum_value_descriptor(&mut self, node: &mut ProtoEnumValueDescriptor) {
        node.special_fields.clear();
    }

    fn start_visit_proto_enum_value_options(&mut self, node: &mut ProtoEnumValueOptions) {
        node.special_fields.clear();
    }

    fn start_visit_proto_oneof_descriptor(&mut self, node: &mut ProtoOneofDescriptor) {
        node.special_fields.clear();
    }

    fn start_visit_proto_oneof_options(&mut self, node: &mut ProtoOneofOptions) {
        node.special_fields.clear();
    }

    fn start_visit_proto_message_options(&mut self, node: &mut ProtoMessageOptions) {
        node.special_fields.clear();
    }

    fn start_visit_proto_reserved_range(&mut self, node: &mut ProtoReservedRange) {
        node.special_fields.clear();
    }

    fn start_visit_proto_service_descriptor(&mut self, node: &mut ProtoServiceDescriptor) {
        node.special_fields.clear();
    }

    fn start_visit_proto_method_descriptor(&mut self, node: &mut ProtoMethodDescriptor) {
        node.special_fields.clear();
    }

    fn start_visit_proto_method_options(&mut self, node: &mut ProtoMethodOptions) {
        node.special_fields.clear();
    }

    fn start_visit_proto_service_options(&mut self, node: &mut ProtoServiceOptions) {
        node.special_fields.clear();
    }
}
