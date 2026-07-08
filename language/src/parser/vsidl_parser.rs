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

#[derive(pest_derive::Parser)]
#[grammar_inline = r##"
//=================================================================
// Basics
//=================================================================

WHITESPACE = _{ " " | "\t" | "\r" | "\n" }
NEWLINE = { "\r" | "\n" }
COMMENT = { "#" ~ (!NEWLINE ~ ANY)* }
IDENTIFIER = ${ (ASCII_ALPHA | "_") ~ (ASCII_ALPHANUMERIC | "_")* }

//=================================================================
// VSIDL
//=================================================================

// Root of the grammar
vsidl_file = {
    SOI ~
    (COMMENT | WHITESPACE)* ~
    (package | sdv_service_bundle | some_ip_mapping | vhal_mapping | apex | host | extension | someip_to_sdv | sdv_to_someip)* ~
    EOI
}

// Top-level VSIDL constructs
package = { "package" ~ ":" ~ qualified_name_str }
sdv_service_bundle = { ("sdv_service_bundle" | "service_bundle" ) ~ "{" ~ service_bundle_body ~ "}" }
some_ip_mapping = { "some_ip_mapping" ~ "{" ~ some_ip_mapping_body ~ "}" }
vhal_mapping = { "vhal_mapping" ~ "{" ~ vhal_mapping_body ~ "}" }
apex = { "apex" ~ "{" ~ apex_body ~ "}" }
host = { "host" ~ "{" ~ host_body ~ "}" }
extension = { "extension" ~ "{" ~ message_body ~ "}" }
any_message = { "[" ~ type_url ~ "]" ~ "{" ~ message_body ~ "}" }

// ServiceBundle Body
service_bundle_body = {
    (
        service_bundle_name_prop |
        publisher |
        subscriber |
        server |
        client |
        unit_type |
        build_configuration |
        (extension) |
        diagnostics_declaration |
        service_bundle_register_reflection_metadata
    )*
}

service_bundle_name_prop = { "name" ~ ":" ~ service_bundle_name_str }
service_bundle_register_reflection_metadata = { "register_reflection_metadata" ~ ":" ~ register_reflection_metadata }

// Publisher
publisher = { "publisher" ~ "{" ~ publisher_body ~ "}" }

publisher_body = {
    (
        publisher_message |
        publisher_topic |
        publisher_channel |
        publisher_capacity |
        publisher_service_unit_name
    )*
}

publisher_message = { ( "type" | "message" ) ~ ":" ~ message_str }
publisher_topic = { ( "topic" ) ~ ":" ~ topic_str }
publisher_channel = { ( "instance" | "channel" ) ~ ":" ~ channel_str }
publisher_capacity = { ( "capacity" ) ~ ":" ~ integer }
publisher_service_unit_name = { "service_unit_name" ~ ":" ~ service_unit_name_str }

// Subscriber
subscriber = { "subscriber" ~ "{" ~ subscriber_body ~ "}" }

subscriber_body = {
    (
        subscriber_message |
        subscriber_topic |
        subscriber_channel
    )*
}

subscriber_message = { ( "type" | "message" ) ~ ":" ~ message_str }
subscriber_topic = { ( "topic" ) ~ ":" ~ topic_str }
subscriber_channel = { ( "instance" | "channel" ) ~ ":" ~ channel_str }

// Server
server = { "server" ~ "{" ~ server_body ~ "}" }

server_body = {
    (
        server_interface |
        server_service_unit_name |
        server_channel
    )*
}

server_interface = { ("interface" | "service" ) ~ ":" ~ service_str }
server_service_unit_name = { "service_unit_name" ~ ":" ~ service_unit_name_str }
server_channel = { "channel" ~ ":" ~ channel_str }

// Client
client = { "client" ~ "{" ~ client_body ~ "}" }

client_body = {
    (
        client_interface |
        client_channel
    )*
}

client_interface = { ("interface" | "service" ) ~ ":" ~ service_str }
client_channel = { "channel" ~ ":" ~ channel_str }

// UnitType
unit_type = { "unit_type" ~ "{" ~ unit_type_body ~ "}" }

unit_type_body = {
    (unit_type_type)*
}

unit_type_type = { "type" ~ ":" ~ qualified_name_str }

// BuildConfiguration
build_configuration = { "build_cfg" ~ "{" ~ build_configuration_body ~ "}" }

build_configuration_body = {
    (
        build_configuration_target_name |
        build_configuration_skip_codegen
    )*
}

build_configuration_target_name = { "target_name" ~ ":" ~ target_name_str }
build_configuration_skip_codegen = { "skip_codegen" ~ ":" ~ skip_codegen }

// APEX
apex_body = {
    (
        apex_name_prop |
        apex_service_bundle_manifest |
        apex_prebuilt_etc
    )*
}
apex_name_prop = { "name" ~ ":" ~ string }
apex_service_bundle_manifest = { "service_bundle_manifest" ~ "{" ~ apex_service_bundle_manifest_body ~ "}" }
apex_prebuilt_etc = { "prebuilt_etc" ~ ":" ~ string }

apex_service_bundle_manifest_body = {
    (
        apex_service_bundle_manifest_name |
        apex_service_bundle_manifest_service_bundle |
        apex_service_bundle_manifest_version_number |
        apex_service_bundle_manifest_version_name |
        apex_service_bundle_manifest_log_tag |
        apex_service_bundle_manifest_native_library |
        apex_service_bundle_manifest_native_library_path |
        apex_service_bundle_manifest_orchestration |
        apex_service_bundle_manifest_authz |
        apex_service_bundle_manifest_concal |
        apex_service_bundle_manifest_preferences |
        apex_service_bundle_manifest_health |
        apex_service_bundle_manifest_diagnostics |
        apex_service_bundle_manifest_someip |
        apex_service_bundle_manifest_vsidl_schema |
        apex_service_bundle_manifest_scheduling |
        apex_service_bundle_manifest_metadata
    )*
}

apex_service_bundle_manifest_name = { "name" ~ ":" ~ string }
apex_service_bundle_manifest_service_bundle = { "service_bundle" ~ ":" ~ string }
apex_service_bundle_manifest_version_number = { "version_number" ~ ":" ~ integer }
apex_service_bundle_manifest_version_name = { "version_name" ~ ":" ~ string }
apex_service_bundle_manifest_log_tag = { "log_tag" ~ ":" ~ string }
apex_service_bundle_manifest_native_library = { "native_library" ~ ":" ~ string }
apex_service_bundle_manifest_native_library_path = { "native_library_path" ~ ":" ~ string }
apex_service_bundle_manifest_orchestration = { "orchestration" ~ "{" ~ resource_body ~ "}" }
apex_service_bundle_manifest_authz = { "authz" ~ "{" ~ resource_body ~ "}" }
apex_service_bundle_manifest_concal = { "concal" ~ "{" ~ resource_body ~ "}" }
apex_service_bundle_manifest_preferences = { "preferences" ~ "{" ~ resource_body ~ "}" }
apex_service_bundle_manifest_health = { "health" ~ "{" ~ resource_body ~ "}" }
apex_service_bundle_manifest_diagnostics = { "diagnostics" ~ "{" ~ resource_body ~ "}" }
apex_service_bundle_manifest_someip = { "someip" ~ "{" ~ resource_body ~ "}" }
apex_service_bundle_manifest_vsidl_schema = { "vsidl_schema" ~ "{" ~ resource_body ~ "}" }
apex_service_bundle_manifest_scheduling = { "scheduling" ~ "{" ~ resource_body ~ "}" }
apex_service_bundle_manifest_metadata = { "metadata" ~ "{" ~ metadata_body ~ "}" }

resource_body = {
    (
        resource_src |
        resource_dst
    )*
}
resource_src = { "src" ~ ":" ~ string }
resource_dst = { "dst" ~ ":" ~ string }

metadata_body = {
    (
        metadata_key |
        metadata_value
    )*
}
metadata_key = { "key" ~ ":" ~ string }
metadata_value = { "value" ~ ":" ~ string }

// Host
host_body = {
    (
        host_name_prop |
        host_vm
    )*
}
host_name_prop = { "name" ~ ":" ~ string }
host_vm = { "vm" ~ "{" ~ host_vm_body ~ "}" }

host_vm_body = {
    (
        host_vm_name |
        host_vm_orchestration |
        host_vm_service_bundle_instance
    )*
}

host_vm_name = { "name" ~ ":" ~ string }
host_vm_orchestration = { "orchestration" ~ "{" ~ vm_orchestration_body ~ "}" }
host_vm_service_bundle_instance = { ("service_bundle_instance" | "instance") ~ "{" ~ service_bundle_instance_body ~ "}" }

vm_orchestration_body = {
    (
        vm_orchestration_group |
        vm_orchestration_state
    )*
}

vm_orchestration_group = { "group" ~ "{" ~ group_body ~ "}" }
group_body = {
    (
        group_name |
        group_subgroup |
        group_subgroup_of
    )*
}
group_name = { "name" ~ ":" ~ string }
group_subgroup = { "subgroup" ~ ":" ~ string }
group_subgroup_of = { "subgroup_of" ~ ":" ~ string }

vm_orchestration_state = { "state" ~ "{" ~ vm_state_body ~ "}" }
vm_state_body = {
    (
        state_condition |
        state_groups_states
    )*
}
state_condition = { "condition" ~ ":" ~ string }
state_groups_states = { "groups_states" ~ "{" ~ states_body ~ "}" }

states_body = {
    (
        states_destroy |
        states_start |
        states_create
    )*
}
states_destroy = { "destroy" ~ ":" ~ string }
states_start = { "start" ~ ":" ~ string }
states_create = { "create" ~ ":" ~ string }

service_bundle_instance_body = {
    (
        service_bundle_instance_service_bundle_manifest |
        service_bundle_instance_name |
        service_bundle_instance_group |
        service_bundle_instance_orchestration |
        service_bundle_instance_health |
        service_bundle_instance_qos
    )*
}

service_bundle_instance_service_bundle_manifest = { "service_bundle_manifest" ~ ":" ~ string }
service_bundle_instance_name = { "name" ~ ":" ~ string }
service_bundle_instance_group = { "group" ~ ":" ~ string }
service_bundle_instance_orchestration = { "orchestration" ~ "{" ~ instance_orchestration_body ~ "}" }
service_bundle_instance_health = { "health" ~ "{" ~ health_body ~ "}" }
service_bundle_instance_qos = { "qos" ~ "{" ~ qos_body ~ "}" }

instance_orchestration_body = {
    (
        instance_orchestration_state |
        instance_orchestration_retries |
        instance_orchestration_custom_mode
    )*
}
instance_orchestration_state = { "state" ~ "{" ~ instance_state_body ~ "}" }
instance_state_body = {
    (
        state_condition |
        state_instances_states
    )*
}
state_instances_states = { "instances_states" ~ "{" ~ states_body ~ "}" }
instance_orchestration_retries = { "retries" ~ ":" ~ integer }
instance_orchestration_custom_mode = { "custom_mode" ~ ":" ~ string }

health_body = {
    (
        health_initial_delay_ms |
        health_period_ms |
        health_num_periods |
        health_task_duration_ms
    )*
}
health_initial_delay_ms = { "initial_delay_ms" ~ ":" ~ integer }
health_period_ms = { "period_ms" ~ ":" ~ integer }
health_num_periods = { "num_periods" ~ ":" ~ integer }
health_task_duration_ms = { "task_duration_ms" ~ ":" ~ integer }

qos_body = {
    (
        qos_topic_name |
        qos_config
    )*
}
qos_topic_name = { "topic" ~ ":" ~ string }
qos_config = { "config" ~ "{" ~ qos_config_body ~ "}" }
qos_config_body = {
    (
        qos_period_threshold_ms |
        qos_latency_threshold_ms
    )*
}
qos_period_threshold_ms = { "qos_period_threshold_ms" ~ ":" ~ integer }
qos_latency_threshold_ms = { "qos_latency_threshold_ms" ~ ":" ~ integer }

// String wrappers for textproto-like syntax
service_bundle_name_str = ${ string }
service_unit_name_str = ${ string }
qualified_name_str = ${ "\"" ~ qualified_name ~ "\"" }
identifier_str = ${ "\"" ~ IDENTIFIER ~ "\"" }
type_url = @{ (ASCII_ALPHANUMERIC | "/" | "." | "_")+ }

// The following rules just tag existing rules to make them distinguishable
// The Pest Tag feature is not enabled in Android
message_str = ${ string }
topic_str = ${ string }
channel_str = ${ string }
service_str = ${ string }
target_name_str = ${ string }
skip_codegen = ${ boolean }
register_reflection_metadata = ${ boolean }

//=================================================================
// Textproto
//=================================================================

message_body = { (any_message | field | message_field | extension)* }
field = { IDENTIFIER ~ ":" ~ value }
value = { string | boolean | number | qualified_name_str | IDENTIFIER }
message_field = { IDENTIFIER ~ "{" ~ message_body ~ "}" }

//=================================================================
// Literals
//=================================================================

qualified_name = @{ "."? ~ (IDENTIFIER ~ ".")* ~ IDENTIFIER }
service_bundle_name = @{ XID_START ~ XID_CONTINUE* }
signed_identifier = { "-" ~ IDENTIFIER }
service_unit_name = @{
    // Starts with a lowercase letter
    'a'..'z' ~
    // Followed by zero or more valid characters (lowercase, digit, or hyphen)
    (
        // The core of the rule matches a valid character.
        // If a hyphen is matched, it must not be followed by another hyphen.
        (
            "-" ~ (!"-" ~ ('a'..'z' | '0'..'9'))
        )
        | ('a'..'z' | '0'..'9')
    )*
}

boolean = @{ "true" | "false" }

string = { single_string | double_string }
single_string = { "'" ~ ((!("'" | NEWLINE | "\\") ~ ANY))* ~ "'" }
double_string = { "\"" ~ ((!("\"" | NEWLINE | "\\") ~ ANY))* ~ "\"" }

// The basic building blocks of numbers
sign = @{ "-" }
digit = @{ '0'..'9' }
dec_unsigned_integer = @{ "0" | '1'..'9' ~ digit* }

// Hexadecimal and Octal Literals
hex_digit = @{ digit | 'a'..'f' | 'A'..'F' }
hex_unsigned_integer = @{ ("0x" | "0X") ~ hex_digit+ }
oct_digit = @{ '0'..'7' }
oct_unsigned_integer = @{ "0" ~ oct_digit+ }

// Signed Integer
integer = { sign? ~ (hex_unsigned_integer | oct_unsigned_integer | dec_unsigned_integer) }

// Floating-point literals
exponent = { ("e" | "E") ~ sign? ~ digit+ }
float = { sign? ~ (
    digit* ~ "." ~ digit+ ~ exponent?
    | dec_unsigned_integer ~ exponent
)}

// A generic number rule
number = { float | integer }

//=================================================================
// Diagnostics
//=================================================================

diagnostics_declaration = { "diagnostics_declaration" ~ "{" ~ diagnostics_declaration_body ~ "}" }
diagnostics_declaration_body = { (
    diagnostics_data_item |
    diagnostics_io_control |
    diagnostics_routine |
    diagnostics_event
)* }

diagnostics_data_item = { "data_item" ~ "{" ~ diagnostics_data_item_body ~ "}" }
diagnostics_data_item_body = {
    (
        diagnostics_data_item_id |
        diagnostics_data_item_message_name |
        diagnostics_data_item_is_writable
    )*
}

diagnostics_data_item_id = { "id" ~ ":" ~ string }
diagnostics_data_item_message_name = { "message_name" ~ ":" ~ string }
diagnostics_data_item_is_writable = { "is_writable" ~ ":" ~ boolean }

diagnostics_io_control = { "io_control" ~ "{" ~ diagnostics_io_control_body ~ "}" }
diagnostics_io_control_body = {
    (
        diagnostics_io_control_id |
        diagnostics_io_control_message_name
    )*
}

diagnostics_io_control_id = { "id" ~ ":" ~ string }
diagnostics_io_control_message_name = { "message_name" ~ ":" ~ string }

diagnostics_routine = { "routine" ~ "{" ~ diagnostics_routine_body ~ "}" }
diagnostics_routine_body = {
    (
        diagnostics_routine_id |
        diagnostics_routine_start |
        diagnostics_routine_stop |
        diagnostics_routine_result
    )*
}

diagnostics_routine_id = { "id" ~ ":" ~ string }
diagnostics_routine_start = { "start" ~ "{" ~ diagnostics_method_body ~ "}" }
diagnostics_routine_stop = { "stop" ~ "{" ~ diagnostics_method_body ~ "}" }
diagnostics_routine_result = { "result" ~ "{" ~ diagnostics_method_body ~ "}" }

diagnostics_method_body = {
    (
        diagnostics_method_request |
        diagnostics_method_response
    )*
}

diagnostics_method_request = { "request" ~ ":" ~ string }
diagnostics_method_response = { "response" ~ ":" ~ string }

diagnostics_event = { "event" ~ "{" ~ diagnostics_event_body ~ "}" }
diagnostics_event_body = {
    (
        diagnostics_event_id |
        diagnostics_event_extended_data_message_name |
        diagnostics_event_fault_listener_mask |
        diagnostics_event_service_unit_name |
        diagnostics_event_topic
    )*
}

diagnostics_event_id = { "id" ~ ":" ~ string }
diagnostics_event_extended_data_message_name = { "extended_data_message_name" ~ ":" ~ string }
diagnostics_event_fault_listener_mask = { "fault_listener_mask" ~ ":" ~ number }
diagnostics_event_service_unit_name = { "service_unit_name" ~ ":" ~ string }
diagnostics_event_topic = { "topic" ~ ":" ~ string }

//=================================================================
// VHAL
//=================================================================

vhal_mapping_body = { (vhal_vehicle_property | vhal_data_source | vhal_area_mapping)* }

vhal_vehicle_property = { "property" ~ "{" ~ (
    vhal_vehicle_prop_config |
    vhal_vehicle_default_value |
    vhal_vehicle_default_area_config
)* ~ "}"}

vhal_vehicle_prop_config = { "prop_config" ~ "{" ~ vhal_vehicle_prop_config_body ~ "}" }
vhal_vehicle_default_value = { "default_value" ~ "{" ~ vhal_default_value_body ~ "}" }
vhal_vehicle_default_area_config = { "default_area_config" ~ "{" ~ vhal_vehicle_area_config_body ~ "}" }

vhal_data_source = { "source" ~ "{" ~ (
    vhal_data_source_unit_type |
    vhal_data_source_action |
    vhal_data_source_field_path |
    vhal_data_source_status_field_path
)* ~ "}" }

vhal_data_source_unit_type = { "unit_type" ~ ":" ~ string }
vhal_data_source_action = { "action" ~ ":" ~ IDENTIFIER }
vhal_data_source_field_path = { "field_path" ~ ":" ~ string }
vhal_data_source_status_field_path = { "status_field_path" ~ ":" ~ string }

vhal_area_mapping = { "area_mapping" ~ "{" ~ (
    vhal_area_mapping_area |
    vhal_area_mapping_publication_instance
)* ~ "}"}

vhal_area_mapping_area = { "area" ~ "{" ~ vhal_property_area_body ~ "}" }
vhal_area_mapping_publication_instance = { "publication_instance" ~ ":" ~ string }

vhal_property_area_body = { (
    vhal_property_area_config |
    vhal_property_area_default_value
)* }

vhal_property_area_config = { "area_config" ~ "{" ~ vhal_vehicle_area_config_body ~ "}" }
vhal_property_area_default_value = { "default_value" ~ "{" ~ vhal_default_value_body ~ "}" }

vhal_default_value_body = { (
    vhal_default_value_string_value |
    vhal_default_value_bytes_value |
    vhal_default_value_int32_values |
    vhal_default_value_int64_values |
    vhal_default_value_float_values
)* }

vhal_default_value_string_value = { "string_value" ~ ":" ~ string }
vhal_default_value_bytes_value = { "bytes_value" ~ ":" ~ string }
vhal_default_value_int32_values = { "int32_values" ~ ":" ~ value }
vhal_default_value_int64_values = { "int64_values" ~ ":" ~ value }
vhal_default_value_float_values = { "float_values" ~ ":" ~ value }

vhal_vehicle_prop_config_body = { (
    vhal_vehicle_prop_config_prop |
    vhal_vehicle_prop_config_access |
    vhal_vehicle_prop_config_change_mode |
    vhal_vehicle_prop_config_area_configs |
    vhal_vehicle_prop_config_config_array |
    vhal_vehicle_prop_config_config_string |
    vhal_vehicle_prop_config_min_sample_rate |
    vhal_vehicle_prop_config_max_sample_rate
)* }

vhal_vehicle_prop_config_prop = { "prop" ~ ":" ~ integer }
vhal_vehicle_prop_config_access = { "access" ~ ":" ~ IDENTIFIER }
vhal_vehicle_prop_config_change_mode = { "change_mode" ~ ":" ~ IDENTIFIER }
vhal_vehicle_prop_config_area_configs = { "area_configs" ~ "{" ~ vhal_vehicle_area_config_body ~ "}" }
vhal_vehicle_prop_config_config_array = { "config_array" ~ ":" ~ value }
vhal_vehicle_prop_config_config_string = { "config_string" ~ ":" ~ string }
vhal_vehicle_prop_config_min_sample_rate = { "min_sample_rate" ~ ":" ~ number }
vhal_vehicle_prop_config_max_sample_rate = { "max_sample_rate" ~ ":" ~ number }

vhal_vehicle_area_config_body = { (
    vhal_vehicle_area_config_area_id |
    vhal_vehicle_area_config_min_int32_value |
    vhal_vehicle_area_config_max_int32_value |
    vhal_vehicle_area_config_min_int64_value |
    vhal_vehicle_area_config_max_int64_value |
    vhal_vehicle_area_config_min_float_value |
    vhal_vehicle_area_config_max_float_value |
    vhal_vehicle_area_config_supported_enum_values |
    vhal_vehicle_area_config_access |
    vhal_vehicle_area_config_support_variable_update_rate
)* }

vhal_vehicle_area_config_area_id = { "area_id" ~ ":" ~ integer }
vhal_vehicle_area_config_min_int32_value = { "min_int32_value" ~ ":" ~ integer }
vhal_vehicle_area_config_max_int32_value = { "max_int32_value" ~ ":" ~ integer }
vhal_vehicle_area_config_min_int64_value = { "min_int64_value" ~ ":" ~ integer }
vhal_vehicle_area_config_max_int64_value = { "max_int64_value" ~ ":" ~ integer }
vhal_vehicle_area_config_min_float_value = { "min_float_value" ~ ":" ~ float }
vhal_vehicle_area_config_max_float_value = { "max_float_value" ~ ":" ~ float }
vhal_vehicle_area_config_supported_enum_values = { "supported_enum_values" ~ ":" ~ value }
vhal_vehicle_area_config_access = { "access" ~ ":" ~ IDENTIFIER }
vhal_vehicle_area_config_support_variable_update_rate = { "support_variable_update_rate" ~ ":" ~ boolean }

//=================================================================
// SOME/IP
//=================================================================

some_ip_mapping_body = { (some_ip_service_mapping | some_ip_sdv_type_mapping)* }

some_ip_service_mapping = { "someip_service_mapping" ~ "{" ~ (
    some_ip_service_id |
    some_ip_version_major |
    some_ip_version_minor |
    some_ip_instance |
    some_ip_instance_impl |
    some_ip_sd_behavior
)* ~ "}" }

some_ip_service_id = { "someip_service_id" ~ ":" ~ integer }
some_ip_version_major = { "version_major" ~ ":" ~ integer }
some_ip_version_minor = { "version_minor" ~ ":" ~ integer }
some_ip_sd_behavior = { "sd_behavior" ~ ":" ~ IDENTIFIER }

some_ip_instance = { "instance" ~ "{" ~ (
    some_ip_instance_id |
    some_ip_sdv_service_unit_parameterization_block |
    some_ip_sdv_topic_parameterization_block
)* ~ "}" }

some_ip_instance_id = { "instance_id" ~ ":" ~ integer }

some_ip_sdv_service_unit_parameterization_block = { "sdv_service_unit_parameterization" ~ "{" ~ (
    some_ip_sdv_service_unit_parameterization_block_key |
    some_ip_sdv_service_unit_parameterization_block_value
)* ~ "}" }

some_ip_sdv_service_unit_parameterization_block_key = { "key" ~ ":" ~ integer }
some_ip_sdv_service_unit_parameterization_block_value = { "value" ~ ":" ~ string }

some_ip_sdv_topic_parameterization_block = { "sdv_topic_parameterization" ~ "{" ~ (
    some_ip_sdv_topic_parameterization_block_key |
    some_ip_sdv_topic_parameterization_block_value
)* ~ "}" }

some_ip_sdv_topic_parameterization_block_key = { "key" ~ ":" ~ integer }
some_ip_sdv_topic_parameterization_block_value = { "value" ~ "{" ~ sdv_topic_parameters_ref ~ "}" }

sdv_topic_parameters_ref = { (
    some_ip_sdv_topic |
    some_ip_capacity
)* }

some_ip_sdv_topic = { "topic" ~ ":" ~ string }
some_ip_capacity = { "capacity" ~ ":" ~ integer }

some_ip_instance_impl = { "instance_impl" ~ "{" ~ (
    some_ip_offered_interface |
    some_ip_offered_event
)* ~ "}" }

some_ip_offered_interface = { "offered_interface" ~ "{" ~ (
    some_ip_offered_interface_sdv_unit_type |
    some_ip_service_unit |
    some_ip_method
)* ~ "}" }

some_ip_offered_interface_sdv_unit_type = { "sdv_unit_type" ~ "{" ~ some_ip_unit_type_ref ~ "}" }
some_ip_service_unit = { "service_unit" ~ ":" ~ integer }

some_ip_unit_type_ref = { (
    some_ip_unit_type_ref_package_name |
    some_ip_unit_type_ref_service_bundle_name |
    some_ip_unit_type_ref_type_name
)* }

some_ip_unit_type_ref_package_name = { "package_name" ~ ":" ~ string }
some_ip_unit_type_ref_service_bundle_name = { "service_bundle_name" ~ ":" ~ string }
some_ip_unit_type_ref_type_name = { "type_name" ~ ":" ~ string }

some_ip_method = { "method" ~ "{" ~ (
    some_ip_method_procedure |
    some_ip_method_method_id |
    request_payload_mapping |
    response_payload_mapping
)* ~ "}" }

some_ip_method_procedure = { "procedure" ~ ":" ~ string }
some_ip_method_method_id = { "method_id" ~ ":" ~ integer }

request_payload_mapping = { "request_payload_mapping" ~ "{" ~ some_ip_struct_body ~ "}" }
response_payload_mapping = { "response_payload_mapping" ~ "{" ~ some_ip_struct_body ~ "}" }

some_ip_offered_event = { "offered_event" ~ "{" ~ (
    some_ip_offered_event_group_id |
    some_ip_offered_event_event_id |
    some_ip_simple_event |
    some_ip_group_event
)* ~ "}" }

some_ip_offered_event_group_id = { "group_id" ~ ":" ~ integer }
some_ip_offered_event_event_id = { "event_id" ~ ":" ~ integer }

some_ip_simple_event = { "simple_event" ~ "{" ~ (
    some_ip_simple_event_sdv_unit_type |
    some_ip_simple_event_service_unit |
    some_ip_simple_event_type_definition |
    some_ip_simple_event_message_translation_mode |
    some_ip_simple_event_topic
)* ~ "}" }

some_ip_simple_event_sdv_unit_type = { "sdv_unit_type" ~ "{" ~ some_ip_unit_type_ref ~ "}" }
some_ip_simple_event_service_unit = { "service_unit" ~ ":" ~ integer }
some_ip_simple_event_type_definition = { "type_definition" ~ "{" ~ some_ip_struct_body ~ "}" }
some_ip_simple_event_message_translation_mode = { "message_translation_mode" ~ ":" ~ IDENTIFIER }
some_ip_simple_event_topic = { "topic" ~ ":" ~ integer }

some_ip_group_event = { "group_event" ~ "{" ~ (
    some_ip_group_event_type_definition |
    some_ip_event_part
)* ~ "}" }

some_ip_group_event_type_definition = { "type_definition" ~ "{" ~ some_ip_struct_body ~ "}" }

some_ip_event_part = { "event_part" ~ "{" ~ (
    some_ip_event_part_sdv_unit_type |
    some_ip_event_part_service_unit |
    some_ip_event_part_field_name_mapping |
    some_ip_event_part_topic
)* ~ "}" }

some_ip_event_part_sdv_unit_type = { "sdv_unit_type" ~ "{" ~ some_ip_unit_type_ref ~ "}" }
some_ip_event_part_service_unit = { "service_unit" ~ ":" ~ integer }
some_ip_event_part_field_name_mapping = { "field_name_mapping" ~ "{" ~ some_ip_map_entry_str_str* ~ "}" }
some_ip_event_part_topic = { "topic" ~ ":" ~ integer }

some_ip_map_entry_str_str = { some_ip_map_entry_key | some_ip_map_entry_value }

some_ip_map_entry_key = { "key" ~ ":" ~ string }
some_ip_map_entry_value = { "value" ~ ":" ~ string }

some_ip_sdv_type_mapping = { "sdv_type_mapping" ~ "{" ~ (
    some_ip_sdv_type_mapping_unit_type |
    some_ip_sdv_type_mapping_service_id |
    some_ip_sdv_type_mapping_version_major |
    some_ip_sdv_type_mapping_version_minor |
    some_ip_sdv_offered_interface |
    some_ip_offered_topic |
    some_ip_service_unit_mapping |
    some_ip_service_oriented_mapping
)* ~ "}" }

some_ip_sdv_type_mapping_unit_type = { "unit_type" ~ "{" ~ some_ip_unit_type_ref ~ "}" }
some_ip_sdv_type_mapping_service_id = { "someip_service_id" ~ ":" ~ integer }
some_ip_sdv_type_mapping_version_major = { "version_major" ~ ":" ~ integer }
some_ip_sdv_type_mapping_version_minor = { "version_minor" ~ ":" ~ integer }

some_ip_sdv_offered_interface = { "offered_interface" ~ "{" ~ (
    some_ip_sdv_method
)* ~ "}" }

some_ip_sdv_method = { "method" ~ "{" ~ (
    some_ip_sdv_method_procedure |
    some_ip_sdv_method_method_id |
    request_payload_mapping |
    response_payload_mapping
)* ~ "}" }

some_ip_sdv_method_procedure = { "procedure" ~ ":" ~ string }
some_ip_sdv_method_method_id = { "method_id" ~ ":" ~ integer }

some_ip_service_oriented_mapping = { "service_oriented_mapping" ~ "{" ~ (
    some_ip_rpc_interface_mapping |
    some_ip_publication_mapping
)* ~ "}" }
some_ip_rpc_interface_mapping = { "rpc_interface_mapping" ~ "{" ~ (
    some_ip_sdv_offered_interface |
    some_ip_rpc_channel_mapping
)* ~ "}" }

some_ip_rpc_channel_mapping = { "rpc_channel_mapping" ~ "{" ~ (
    some_ip_rpc_channel_mapping_channel |
    some_ip_rpc_channel_mapping_instance_id
)* ~ "}" }

some_ip_rpc_channel_mapping_channel = { "channel" ~ ":" ~ channel_str }
some_ip_rpc_channel_mapping_instance_id = { "instance_id" ~ ":" ~ integer }

some_ip_publication_mapping = { "publication_mapping" ~ "{" ~ (
    some_ip_offered_topic |
    some_ip_topic_mapping
)* ~ "}" }

some_ip_topic_mapping = { "topic_mapping" ~ "{" ~ (
    some_ip_topic_mapping_topic |
    some_ip_topic_mapping_instance_id |
    some_ip_fire_and_forget_method
)* ~ "}" }

some_ip_topic_mapping_topic = { "topic" ~ ":" ~ topic_str }
some_ip_topic_mapping_instance_id = { "instance_id" ~ ":" ~ integer }

some_ip_offered_topic = { "offered_topic" ~ "{" ~ (
    some_ip_offered_topic_type_definition |
    some_ip_simple_mapping |
    some_ip_offered_topic_someip_ff_methods |
    some_ip_multipub_topic_info
)* ~ "}" }

some_ip_offered_topic_type_definition = { "type_definition" ~ "{" ~ some_ip_struct_body ~ "}" }
some_ip_offered_topic_someip_ff_methods = { "someip_ff_methods" ~ ":" ~ boolean }

some_ip_simple_mapping = { "simple_mapping" ~ "{" ~ (
    some_ip_simple_mapping_group_id |
    some_ip_simple_mapping_event_id
)* ~ "}" }

some_ip_simple_mapping_group_id = { "group_id" ~ ":" ~ integer }
some_ip_simple_mapping_event_id = { "event_id" ~ ":" ~ integer }

some_ip_multipub_topic_info = { "multipub_topic_info" ~ "{" ~ (
    some_ip_multipub_topic_info_someip_instance_id
)* ~ "}" }

some_ip_multipub_topic_info_someip_instance_id = { "someip_instance_id" ~ ":" ~ integer }

some_ip_service_unit_mapping = { "service_unit_mapping" ~ "{" ~ (
    some_ip_service_unit_mapping_service_unit_id |
    some_ip_service_unit_mapping_instance_id |
    some_ip_fire_and_forget_method
)* ~ "}" }

some_ip_service_unit_mapping_service_unit_id = { "service_unit_id" ~ "{" ~ some_ip_service_unit_id_block ~ "}" }
some_ip_service_unit_mapping_instance_id = { "instance_id" ~ ":" ~ integer }

some_ip_service_unit_id_block = { (
    some_ip_service_unit_id_vm_name |
    some_ip_service_unit_id_package_name |
    some_ip_service_unit_id_service_bundle_name |
    some_ip_service_unit_id_service_instance_name |
    some_ip_service_unit_id_service_unit_name
)* }

some_ip_service_unit_id_vm_name = { "vm_name" ~ ":" ~ string }
some_ip_service_unit_id_package_name = { "package_name" ~ ":" ~ string }
some_ip_service_unit_id_service_bundle_name = { "service_bundle_name" ~ ":" ~ string }
some_ip_service_unit_id_service_instance_name = { "service_instance_name" ~ ":" ~ string }
some_ip_service_unit_id_service_unit_name = { "service_unit_name" ~ ":" ~ string }

some_ip_fire_and_forget_method = { "fire_and_forget_method" ~ "{" ~ (
    some_ip_fire_and_forget_method_service_id |
    some_ip_fire_and_forget_method_instance_id |
    some_ip_fire_and_forget_method_version_major |
    some_ip_fire_and_forget_method_version_minor |
    some_ip_fire_and_forget_method_method_id
)* ~ "}" }

some_ip_fire_and_forget_method_service_id = { "service_id" ~ ":" ~ integer }
some_ip_fire_and_forget_method_instance_id = { "instance_id" ~ ":" ~ integer }
some_ip_fire_and_forget_method_version_major = { "version_major" ~ ":" ~ integer }
some_ip_fire_and_forget_method_version_minor = { "version_minor" ~ ":" ~ integer }
some_ip_fire_and_forget_method_method_id = { "method_id" ~ ":" ~ integer }

some_ip_type = { some_ip_type_someip_primitive |
              ( "someip_string" ~ "{" ~ some_ip_string_body ~ "}" ) |
              ( "someip_array" ~ "{" ~ some_ip_array_body ~ "}" ) |
              ( "someip_struct" ~ "{" ~ some_ip_struct_body ~ "}" ) }

some_ip_type_someip_primitive = { "someip_primitive" ~ ":" ~ IDENTIFIER }

some_ip_string_body = { (
    some_ip_string_body_fixed_length |
    some_ip_string_body_length_field_size |
    some_ip_string_body_string_encoding
)* }

some_ip_string_body_fixed_length = { "fixed_length" ~ ":" ~ integer }
some_ip_string_body_length_field_size = { "length_field_size" ~ ":" ~ IDENTIFIER }
some_ip_string_body_string_encoding = { "string_encoding" ~ ":" ~ IDENTIFIER }

some_ip_array_body = { (
    some_ip_array_body_fixed_length |
    some_ip_array_body_length_field_size |
    some_ip_array_type
)* }

some_ip_array_body_fixed_length = { "fixed_length" ~ ":" ~ integer }
some_ip_array_body_length_field_size = { "length_field_size" ~ ":" ~ IDENTIFIER }
some_ip_array_type = { "array_type" ~ "{" ~ some_ip_type ~ "}" }

some_ip_struct_body = { (
    some_ip_struct_body_length_field_size |
    some_ip_struct_field
)* }

some_ip_struct_body_length_field_size = { "length_field_size" ~ ":" ~ IDENTIFIER }

some_ip_struct_field = { "field" ~ "{" ~ (
    some_ip_struct_field_data_tag |
    some_ip_struct_field_field_name |
    some_ip_struct_field_type
)* ~ "}" }

some_ip_struct_field_data_tag = { "data_tag" ~ ":" ~ integer }
some_ip_struct_field_field_name = { "field_name" ~ ":" ~ string }
some_ip_struct_field_type = { "field_type" ~ "{" ~ some_ip_type ~ "}" }

//=================================================================
// SOME/IP v2
//=================================================================

// Shared SOME/IP v2 fields
someip_service_id_field = { "service_id" ~ ":" ~ integer }
someip_major_version_field = { "major_version" ~ ":" ~ integer }
someip_minor_version_field = { "minor_version" ~ ":" ~ integer }
someip_instance_id_field = { "instance_id" ~ ":" ~ integer }
someip_group_id_field = { "group_id" ~ ":" ~ integer }
someip_event_id_field = { "event_id" ~ ":" ~ integer }
someip_method_id_field = { "method_id" ~ ":" ~ integer }

// SOME/IP to SDV (v2)
someip_to_sdv = { "someip_to_sdv" ~ "{" ~ someip_to_sdv_body ~ "}" }
someip_to_sdv_body = { (
    someip_service_id_field |
    someip_major_version_field |
    someip_minor_version_field |
    someip_instance_id_field |
    someip_to_sdv_sd_mode |
    someip_to_sdv_event |
    someip_to_sdv_server |
    someip_to_sdv_splittable_event
)* }

someip_to_sdv_sd_mode = { "sd_mode" ~ ":" ~ IDENTIFIER }

someip_to_sdv_event = { "event" ~ "{" ~ someip_to_sdv_event_body ~ "}" }
someip_to_sdv_event_body = { (
    someip_to_sdv_event_source |
    someip_publisher
)* }
someip_to_sdv_event_source = { "source" ~ "{" ~ someip_event_source_body ~ "}" }
someip_event_source_body = { (
    someip_group_id_field |
    someip_event_id_field
)* }

someip_publisher = { "publisher" ~ "{" ~ someip_publisher_body ~ "}" }
someip_publisher_body = {
    (
        publisher_message |
        publisher_topic |
        publisher_service_unit_name |
        publisher_capacity |
        someip_publisher_message_mapping
    )*
}
someip_publisher_message_mapping = { "message_mapping" ~ ":" ~ message_str }

someip_to_sdv_server = { "server" ~ "{" ~ someip_to_sdv_server_body ~ "}" }
someip_to_sdv_server_body = { (
    someip_rpc_service |
    someip_rpc_channel |
    someip_rpc_method
)* }
someip_rpc_service = { "service" ~ ":" ~ service_str }
someip_rpc_channel = { "channel" ~ ":" ~ channel_str }
someip_rpc_method = { "method" ~ "{" ~ someip_rpc_method_body ~ "}" }

someip_rpc_method_body = { (
    someip_rpc_method_id |
    someip_rpc_method_name |
    someip_rpc_method_service_arg_mapping |
    someip_rpc_method_service_return_mapping
)* }
someip_rpc_method_id = { "id" ~ ":" ~ integer }
someip_rpc_method_name = { "name" ~ ":" ~ string }
someip_rpc_method_service_arg_mapping = { "service_arg_mapping" ~ ":" ~ string }
someip_rpc_method_service_return_mapping = { "service_return_mapping" ~ ":" ~ string }

someip_to_sdv_splittable_event = { "splittable_event" ~ "{" ~ someip_splittable_event_body ~ "}" }
someip_splittable_event_body = { (
    someip_splittable_event_source |
    someip_splittable_event_event_message |
    someip_publisher
)* }
someip_splittable_event_source = { "source" ~ "{" ~ someip_event_source_body ~ "}" }
someip_splittable_event_event_message = { "event_message" ~ ":" ~ message_str }

// SDV to SOME/IP (v2)
sdv_to_someip = { "sdv_to_someip" ~ "{" ~ sdv_to_someip_body ~ "}" }
sdv_to_someip_body = { (
    someip_subscriber |
    someip_client
)* }

someip_subscriber = { "subscriber" ~ "{" ~ someip_subscriber_body ~ "}" }
someip_subscriber_body = { (
    subscriber_message |
    subscriber_topic |
    someip_subscriber_message_mapping |
    someip_subscriber_someip_event |
    someip_subscriber_someip_ff_trigger
)* }
someip_subscriber_message_mapping = { "message_mapping" ~ ":" ~ message_str }
someip_subscriber_someip_event = { "event" ~ "{" ~ someip_event_body ~ "}" }
someip_subscriber_someip_ff_trigger = { "ff_trigger" ~ "{" ~ someip_ff_trigger_body ~ "}" }

someip_event_body = { (
    someip_service_id_field |
    someip_major_version_field |
    someip_minor_version_field |
    someip_instance_id_field |
    someip_group_id_field |
    someip_event_id_field
)* }

someip_ff_trigger_body = { (
    someip_service_id_field |
    someip_major_version_field |
    someip_minor_version_field |
    someip_instance_id_field |
    someip_method_id_field
)* }

someip_client = { "client" ~ "{" ~ someip_client_body ~ "}" }
someip_client_body = { (
    someip_rpc_service |
    someip_rpc_channel |
    someip_client_service_instance |
    someip_rpc_method
)* }
someip_client_service_instance = { "service_instance" ~ "{" ~ someip_service_instance_body ~ "}" }

someip_service_instance_body = { (
    someip_service_id_field |
    someip_major_version_field |
    someip_minor_version_field |
    someip_instance_id_field
)* }
"##]
pub struct VsidlParser;

use pest::error::Error as PestError;
use pest::error::ErrorVariant;
use std::collections::BTreeSet;

impl Rule {
    /// Returns a human-friendly name for the rule, used in error messages.
    pub fn to_friendly_string(&self) -> &str {
        match self {
            Rule::EOI => "end of file",
            Rule::NEWLINE => "newline",
            Rule::COMMENT => "comment",
            Rule::IDENTIFIER => "identifier",

            Rule::vsidl_file => "VSIDL content",
            Rule::package => "'package:'",
            Rule::sdv_service_bundle => "'service_bundle {'",
            Rule::some_ip_mapping => "'some_ip_mapping {'",
            Rule::someip_to_sdv => "'someip_to_sdv {'",
            Rule::sdv_to_someip => "'sdv_to_someip {'",
            Rule::vhal_mapping => "'vhal_mapping {'",
            Rule::apex => "'apex {'",
            Rule::host => "'host {'",
            Rule::extension => "'extension {'",
            Rule::any_message => "'[...] {'",

            Rule::service_bundle_name_prop => "'name:'",
            Rule::publisher | Rule::someip_publisher => "'publisher {'",
            Rule::subscriber | Rule::someip_subscriber => "'subscriber {'",
            Rule::server | Rule::someip_to_sdv_server => "'server {'",
            Rule::client | Rule::someip_client => "'client {'",
            Rule::unit_type => "'unit_type {'",
            Rule::build_configuration => "'build_cfg {'",

            Rule::apex_service_bundle_manifest => "'service_bundle_manifest {'",
            Rule::host_vm => "'vm {'",
            Rule::vm_orchestration_group => "'group {'",
            Rule::vm_orchestration_state | Rule::instance_orchestration_state => "'state {'",
            Rule::host_vm_service_bundle_instance => "'service_bundle_instance {' or 'instance {'",
            Rule::service_bundle_instance_orchestration | Rule::host_vm_orchestration => {
                "'orchestration {'"
            }
            Rule::service_bundle_instance_health => "'health {'",

            Rule::some_ip_service_oriented_mapping => "'service_oriented_mapping {'",
            Rule::some_ip_rpc_interface_mapping => "'rpc_interface_mapping {'",
            Rule::some_ip_rpc_channel_mapping => "'rpc_channel_mapping {'",
            Rule::some_ip_publication_mapping => "'publication_mapping {'",
            Rule::some_ip_topic_mapping => "'topic_mapping {'",

            Rule::publisher_message | Rule::subscriber_message => "'message:' or 'type:'",
            Rule::someip_publisher_message_mapping | Rule::someip_subscriber_message_mapping => {
                "'message_mapping:'"
            }
            Rule::publisher_channel
            | Rule::subscriber_channel
            | Rule::server_channel
            | Rule::client_channel => "'channel:' or 'instance:'",
            Rule::publisher_capacity => "'capacity:'",
            Rule::publisher_service_unit_name | Rule::server_service_unit_name => {
                "'service_unit_name:'"
            }

            Rule::some_ip_rpc_channel_mapping_channel
            | Rule::some_ip_simple_event_topic
            | Rule::some_ip_event_part_topic
            | Rule::some_ip_topic_mapping_topic => "'channel:' or 'topic:'",

            Rule::some_ip_rpc_channel_mapping_instance_id
            | Rule::some_ip_topic_mapping_instance_id => "'instance_id:'",

            Rule::server_interface | Rule::client_interface => "'interface:' or 'service:'",
            Rule::unit_type_type => "'type:'",
            Rule::build_configuration_target_name => "'target_name:'",
            Rule::build_configuration_skip_codegen => "'skip_codegen:'",

            Rule::qualified_name_str | Rule::message_str | Rule::service_str => {
                "quoted name (e.g. \"pkg.Type\")"
            }
            Rule::service_bundle_name_str => "quoted name (e.g. \"MyBundle\")",
            Rule::service_unit_name_str => "quoted name (e.g. \"my-unit\")",
            Rule::identifier_str | Rule::channel_str => "quoted identifier (e.g. \"instance1\")",
            Rule::target_name_str => "quoted target name",

            Rule::string => "string literal",
            Rule::boolean => "boolean (true/false)",
            Rule::number => "number",
            Rule::integer => "integer",
            Rule::float => "float",

            Rule::diagnostics_event_topic => "'topic:'",

            _ => "valid VSIDL construct",
        }
    }

    /// Returns a list of child `Rule`s that are allowed to be repeated within the given parent `body_rule`.
    ///
    /// While the Pest grammar may technically allow any block to be repeated, the underlying
    /// VSIDL Protobuf schema (`.proto` files) strictly defines which fields are `repeated` and
    /// which are singular. This function acts as a allowlist mapping the Protobuf cardinality
    /// rules back to the Pest AST.
    ///
    /// `validate_no_duplicates` uses this allowlist to emit warnings when a user repeats a field
    /// that is supposed to be singular (e.g. multiple `build_cfg` blocks in a `service_bundle`).
    pub fn get_repeated_rules(&self) -> &'static [Rule] {
        match self {
            Rule::vsidl_file => &[
                Rule::sdv_service_bundle,
                Rule::some_ip_mapping,
                Rule::vhal_mapping,
                Rule::apex,
                Rule::host,
                Rule::extension,
            ],
            Rule::service_bundle_body => &[
                Rule::publisher,
                Rule::subscriber,
                Rule::server,
                Rule::client,
                Rule::extension,
                Rule::unit_type,
            ],
            Rule::publisher_body => &[Rule::publisher_channel, Rule::publisher_topic],
            Rule::subscriber_body => &[Rule::subscriber_channel, Rule::subscriber_topic],
            Rule::apex_body => &[Rule::apex_service_bundle_manifest, Rule::apex_prebuilt_etc],
            Rule::apex_service_bundle_manifest_body => {
                &[Rule::apex_service_bundle_manifest_metadata]
            }
            Rule::host_body => &[Rule::host_vm],
            Rule::host_vm_body => &[Rule::host_vm_service_bundle_instance],
            Rule::vm_orchestration_body => {
                &[Rule::vm_orchestration_group, Rule::vm_orchestration_state]
            }
            Rule::group_body => &[Rule::group_subgroup, Rule::group_subgroup_of],
            Rule::states_body => &[Rule::states_destroy, Rule::states_start, Rule::states_create],
            Rule::service_bundle_instance_body => &[
                Rule::service_bundle_instance_name,
                Rule::service_bundle_instance_group,
                Rule::service_bundle_instance_qos,
            ],
            Rule::instance_orchestration_body => {
                &[Rule::instance_orchestration_state, Rule::instance_orchestration_custom_mode]
            }
            Rule::diagnostics_declaration_body => &[
                Rule::diagnostics_data_item,
                Rule::diagnostics_io_control,
                Rule::diagnostics_routine,
                Rule::diagnostics_event,
            ],
            Rule::some_ip_mapping_body => {
                &[Rule::some_ip_service_mapping, Rule::some_ip_sdv_type_mapping]
            }
            Rule::some_ip_service_mapping => &[Rule::some_ip_instance, Rule::some_ip_instance_impl],
            Rule::some_ip_instance_impl => &[Rule::some_ip_method],
            Rule::some_ip_group_event => &[Rule::some_ip_event_part],
            Rule::some_ip_sdv_type_mapping => &[Rule::some_ip_service_unit_mapping],
            Rule::some_ip_service_unit_mapping => &[Rule::some_ip_fire_and_forget_method],
            Rule::some_ip_rpc_interface_mapping => &[Rule::some_ip_rpc_channel_mapping],
            Rule::some_ip_publication_mapping => &[Rule::some_ip_topic_mapping],
            Rule::some_ip_topic_mapping => &[Rule::some_ip_fire_and_forget_method],
            Rule::some_ip_struct_body => &[Rule::some_ip_struct_field],
            Rule::vhal_mapping_body => &[Rule::vhal_area_mapping],
            Rule::vhal_default_value_body => &[
                Rule::vhal_default_value_int32_values,
                Rule::vhal_default_value_int64_values,
                Rule::vhal_default_value_float_values,
            ],
            Rule::message_body => {
                &[Rule::field, Rule::message_field, Rule::any_message, Rule::extension]
            }
            Rule::someip_to_sdv_body => &[
                Rule::someip_to_sdv_event,
                Rule::someip_to_sdv_server,
                Rule::someip_to_sdv_splittable_event,
            ],
            Rule::someip_to_sdv_server => &[Rule::someip_rpc_method],
            Rule::someip_splittable_event_body => &[Rule::someip_publisher],
            Rule::someip_subscriber_body => &[Rule::someip_subscriber_someip_ff_trigger],
            Rule::someip_client_body => &[Rule::someip_rpc_method],
            Rule::sdv_to_someip_body => &[Rule::someip_subscriber, Rule::someip_client],
            _ => &[],
        }
    }
}

/// Formats a Pest error into a human-friendly single-line string.
pub fn format_pest_error(e: &PestError<Rule>) -> String {
    match &e.variant {
        ErrorVariant::ParsingError { positives, .. } => {
            let friendly_positives: BTreeSet<&str> =
                positives.iter().map(|r| r.to_friendly_string()).collect();

            if friendly_positives.is_empty() {
                return e.to_string();
            }

            let mut v: Vec<_> = friendly_positives.into_iter().collect();
            // Filter out generic "valid VSIDL construct" if we have more specific ones
            if v.len() > 1 {
                v.retain(|&s| s != "valid VSIDL construct");
            }

            let expected = if v.len() > 1 {
                let last = v.pop().unwrap();
                format!("{} or {}", v.join(", "), last)
            } else {
                v[0].to_string()
            };
            format!("Expected {}", expected)
        }
        ErrorVariant::CustomError { message } => message.clone(),
    }
}

pub fn validate_no_duplicates(
    pair: pest::iterators::Pair<Rule>,
    file_path: &str,
) -> Vec<crate::DetailedError> {
    let mut errors = Vec::new();
    validate_no_duplicates_internal(pair, file_path, &mut errors);
    errors
}

fn validate_no_duplicates_internal(
    pair: pest::iterators::Pair<Rule>,
    file_path: &str,
    errors: &mut Vec<crate::DetailedError>,
) {
    let rule = pair.as_rule();
    let repeated_rules = rule.get_repeated_rules();

    let is_body_or_file = match rule {
        Rule::vsidl_file => true,
        _ => format!("{:?}", rule).ends_with("_body") || !repeated_rules.is_empty(),
    };

    let mut children_by_rule: std::collections::HashMap<Rule, Vec<pest::iterators::Pair<Rule>>> =
        std::collections::HashMap::new();

    for child in pair.into_inner() {
        let child_rule = child.as_rule();
        if child_rule == Rule::COMMENT {
            continue;
        }

        validate_no_duplicates_internal(child.clone(), file_path, errors);

        if is_body_or_file {
            children_by_rule.entry(child_rule).or_default().push(child);
        }
    }

    for (child_rule, children) in children_by_rule {
        if !repeated_rules.contains(&child_rule) && children.len() > 1 {
            let total_children = children.len();

            for (idx, child) in children.iter().enumerate() {
                let keyword: String = child
                    .as_str()
                    .chars()
                    .take_while(|&c| c.is_alphanumeric() || c == '_')
                    .collect();

                // Differentiate the message for the last occurrence vs previous ones
                let status_message = if idx == total_children - 1 {
                    "This occurrence is used."
                } else {
                    "This occurrence is ignored."
                };

                errors.push(crate::DetailedError {
                    message: format!(
                        "Field '{}' is repeated but expected to be singular. {}",
                        keyword, status_message
                    ),
                    file_path: Some(std::path::PathBuf::from(file_path)),
                    span: Some((child.as_span().start(), child.as_span().end())),
                });
            }
        }
    }
}

#[cfg(test)]
mod test_coverage {
    use super::*;
    use pest::Parser;
    use std::collections::HashSet;

    #[test]
    fn test_extension_parsing() {
        let vsidl_content =
            std::fs::read_to_string("tests_vsidl_v1/vsidl/all_ast_node_types.vsidl").unwrap();
        let _pairs = VsidlParser::parse(Rule::vsidl_file, &vsidl_content)
            .unwrap_or_else(|e| panic!("failed to parse vsidl file with extension: {}", e));
    }

    #[test]
    fn test_all_rules_covered() {
        let vsidl_content =
            std::fs::read_to_string("tests_vsidl_v1/vsidl/all_ast_node_types.vsidl").unwrap();
        let pairs = VsidlParser::parse(Rule::vsidl_file, &vsidl_content)
            .unwrap_or_else(|e| panic!("{}", e));

        let mut covered_rules = HashSet::new();
        collect_rules(pairs, &mut covered_rules);

        let all_rules = get_all_rules_from_grammar();
        let mut missing_rules = Vec::new();
        for rule_name in all_rules {
            if is_allowed_to_be_untested(&rule_name) {
                continue;
            }

            // Since we can't iterate over the Rule enum, we check if any of the covered rules
            // has a debug representation matching our name.
            if !covered_rules.iter().any(|r| format!("{:?}", r) == rule_name) {
                missing_rules.push(rule_name);
            }
        }

        if !missing_rules.is_empty() {
            panic!(
                "The following rules are not covered by all_ast_node_types.vsidl: {:?}. Please update the file to cover these rules.",
                missing_rules
            );
        }
    }

    fn collect_rules(pairs: pest::iterators::Pairs<'_, Rule>, covered_rules: &mut HashSet<Rule>) {
        for pair in pairs {
            covered_rules.insert(pair.as_rule());
            collect_rules(pair.into_inner(), covered_rules);
        }
    }

    fn get_all_rules_from_grammar() -> Vec<String> {
        use pest_meta::parser::{self, Rule as MetaRule};

        let source = include_str!("vsidl_parser.rs");
        // Extract the grammar string from the source
        let start_marker = "r##\"";
        let end_marker = "\"##]";
        let start_idx =
            source.find(start_marker).expect("Could not find grammar start") + start_marker.len();
        let end_idx = source.find(end_marker).expect("Could not find grammar end");
        let grammar = &source[start_idx..end_idx];

        let pairs =
            parser::parse(MetaRule::grammar_rules, grammar).expect("Could not parse grammar");

        let mut rules = Vec::new();
        for pair in pairs {
            if pair.as_rule() == MetaRule::grammar_rule {
                let name = pair.into_inner().next().unwrap().as_str().to_string();
                rules.push(name);
            }
        }
        rules
    }

    fn is_allowed_to_be_untested(name: &str) -> bool {
        name.starts_with('_')
        || name == "WHITESPACE"
        || matches!(name, "EOI" | "SOI")
        // The following rules that are unreachable or don't produce tokens in the AST because they are
        // only used inside atomic rules, or are intentionally unused alternatives.
        || matches!(name,
            "identifier_str" |
            "service_bundle_name" |
            "signed_identifier" |
            "service_unit_name" |
            "digit" |
            "hex_digit" |
            "oct_digit" |
            "dec_unsigned_integer" |
            "hex_unsigned_integer" |
            "oct_unsigned_integer" |
            "sign" |
            "NEWLINE"
        )
        // The following rules are deprecated and have no effect
        || matches!(name,
            "unit_type" |
            "unit_type_type" |
            "unit_type_body" |
            "extension" |
            "any_message" |
            "type_url" |
            "message_body" |
            "field" |
            "message_field"
        )
        // The following rules are not covered due to known bugs.
        // Remove them from this list once the respective bug is fixed.
        // || matches!(name, ) // Currently none
    }

    #[test]
    fn test_duplicated_fields_issue_warnings() {
        let vsidl_content = r#"
package: "test.duplicate"
service_bundle {
    name: "MyBundle"
    build_cfg {
        target_name: "target1"
    }
    build_cfg {
        target_name: "target2"
    }
}
"#;
        let parsed_file = VsidlParser::parse(Rule::vsidl_file, vsidl_content).unwrap();

        let file_pair = parsed_file.into_iter().next().unwrap();
        let warnings = crate::vsidl_parser::validate_no_duplicates(file_pair.clone(), "test.vsidl");

        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].message.contains("build_cfg"));
        assert!(warnings[0].message.contains("This occurrence is ignored."));
        assert!(warnings[1].message.contains("build_cfg"));
        assert!(warnings[1].message.contains("This occurrence is used."));
    }
}
