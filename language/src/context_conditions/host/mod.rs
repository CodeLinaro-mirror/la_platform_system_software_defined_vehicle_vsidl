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

mod host_name_unique;
pub use host_name_unique::HostNameUnique;
mod instance_name_kebab_case;
pub use instance_name_kebab_case::InstanceNameKebabCase;
mod instance_group_in_same_vm;
pub use instance_group_in_same_vm::InstanceGroupInSameVm;
mod instance_name_unique_per_bundle;
pub use instance_name_unique_per_bundle::InstanceNameUniquePerBundle;
mod vm_name_unique_per_host;
pub use vm_name_unique_per_host::VmNameUniquePerHost;
mod instance_service_bundle_manifest_reference_valid;
pub use instance_service_bundle_manifest_reference_valid::InstanceServiceBundleManifestReferenceValid;
