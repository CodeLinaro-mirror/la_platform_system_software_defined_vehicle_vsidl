// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use vsidl_v1::syntax::host::vm::service_bundle_instance::{Health, QualityOfService};

#[derive(Serialize, Clone, Default)]
pub struct ApexData {
    pub year: i32,
    pub package_name: String,
    pub base_package_name: String,
    pub short_name: String,
    pub service_bundle_names: Vec<String>,
    pub service_bundles: Vec<ServiceBundleApexData>,
    pub vms: Vec<VmApexData>,
    pub acls: AclData,
    pub permissions: BTreeMap<String, PermissionBundleData>,
    pub use_permissions: bool,
    pub generate_vm_configs: bool,
    pub has_vsidl_config: bool,
    pub default_vm_name: String,
}

#[derive(Serialize, Clone, Default)]
pub struct ResourceData {
    pub src: Option<String>,
    pub target_name: String,
    pub filename: String,
    pub sub_dir: Option<String>,
}

#[derive(Serialize, Clone, Default)]
pub struct ServiceBundleApexData {
    pub name: String,
    pub full_name: String,
    pub short_name: String,
    pub snake_case_name: String,
    pub package_name: String,
    pub version_number: i32,
    pub version_name: String,
    pub log_tag: Option<String>,
    pub native_library_path: String,
    pub metadata: Vec<MetadataData>,
    pub all_instances: Vec<String>,
    #[serde(
        serialize_with = "vsidl_v1_common::serde_utils::serialize_proto_opt",
        deserialize_with = "vsidl_v1_common::serde_utils::deserialize_proto_opt",
        default
    )]
    pub health: Option<Health>,
    #[serde(
        serialize_with = "vsidl_v1_common::serde_utils::serialize_proto_vec",
        deserialize_with = "vsidl_v1_common::serde_utils::deserialize_proto_vec",
        default
    )]
    pub qos: Vec<QualityOfService>,
    pub resources: BTreeMap<String, ResourceData>,
}

#[derive(Serialize, Clone, Default)]
pub struct MetadataData {
    pub key: String,
    pub value: String,
}

#[derive(Serialize, Clone, Default)]
pub struct VmApexData {
    pub name: String,
    pub instances: Vec<ServiceBundleInstanceApexData>,
    pub groups: Vec<VmGroupApexData>,
    pub states: Vec<OrchestrationStateApexData>,
}

#[derive(Serialize, Clone, Default)]
pub struct ServiceBundleInstanceApexData {
    pub service_bundle: String,
    pub service_bundle_full_name: String,
    pub package_name: String,
    pub instance_names: Vec<String>,
    pub groups: Vec<InstanceGroupApexData>,
    pub retries: Option<i32>,
    pub custom_modes: Vec<String>,
    pub states: Vec<OrchestrationStateApexData>,
    pub orchestration: ResourceData,
    pub health_resource: ResourceData,
    #[serde(
        serialize_with = "vsidl_v1_common::serde_utils::serialize_proto_opt",
        deserialize_with = "vsidl_v1_common::serde_utils::deserialize_proto_opt",
        default
    )]
    pub health: Option<Health>,
    #[serde(
        serialize_with = "vsidl_v1_common::serde_utils::serialize_proto_vec",
        deserialize_with = "vsidl_v1_common::serde_utils::deserialize_proto_vec",
        default
    )]
    pub qos: Vec<QualityOfService>,
}

#[derive(Serialize, Clone, Default)]
pub struct InstanceGroupApexData {
    pub name: String,
    pub instance_names: Vec<String>,
}

#[derive(Serialize, Clone, Default)]
pub struct VmGroupApexData {
    pub name: String,
    pub subgroups: Vec<String>,
}

#[derive(Serialize, Clone, Default)]
pub struct OrchestrationStateApexData {
    pub condition: Option<String>,
    pub destroyed: Vec<String>,
    pub started: Vec<String>,
    pub created: Vec<String>,
}

#[derive(Serialize, Clone, Default)]
pub struct AclData {
    pub message_unit_types: Vec<AclUnitType>,
    pub message_service_units: Vec<AclServiceUnit>,
    pub rpc_unit_types: Vec<AclUnitType>,
    pub rpc_service_units: Vec<AclServiceUnit>,
}

#[derive(Serialize, Clone, Default)]
pub struct AclUnitType {
    pub name: String,
    pub acl_name: String,
    pub members: BTreeSet<String>,
}

#[derive(Serialize, Clone, Default)]
pub struct AclServiceUnit {
    pub name: String,
    pub acl_name: String,
    pub members: BTreeSet<String>,
}

#[derive(Serialize, Clone, Default)]
pub struct PermissionBundleData {
    pub publishers: Vec<PermissionPublisher>,
    pub subscribers: Vec<PermissionSubscriber>,
    pub servers: Vec<PermissionServer>,
    pub clients: Vec<PermissionClient>,
}

#[derive(Serialize, Clone, Default)]
pub struct PermissionPublisher {
    pub message: String,
    pub topics: Vec<String>,
    pub allow_all_topics: bool,
}

#[derive(Serialize, Clone, Default)]
pub struct PermissionSubscriber {
    pub message: String,
    pub topics: Vec<String>,
    pub allow_all_topics: bool,
}

#[derive(Serialize, Clone, Default)]
pub struct PermissionServer {
    pub service: String,
    pub channels: Vec<String>,
    pub allow_all_channels: bool,
}

#[derive(Serialize, Clone, Default)]
pub struct PermissionClient {
    pub service: String,
    pub channels: Vec<String>,
    pub allow_all_channels: bool,
}
