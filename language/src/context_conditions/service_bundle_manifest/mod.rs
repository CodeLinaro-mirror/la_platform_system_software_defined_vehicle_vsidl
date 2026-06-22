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

mod manifest_dst_path_prefix;
pub use manifest_dst_path_prefix::ManifestDstPathPrefix;
mod manifest_dst_path_unique;
pub use manifest_dst_path_unique::ManifestDstPathUnique;
mod manifest_package_match;
pub use manifest_package_match::ManifestPackageMatch;
mod manifest_reference_valid;
pub use manifest_reference_valid::ServiceBundleManifestReferenceValid;
mod manifest_src_path_exists;
pub use manifest_src_path_exists::ManifestSrcPathExists;
mod manifest_config_valid_parse;
pub use manifest_config_valid_parse::ManifestConfigValidParse;
mod one_manifest_per_bundle;
pub use one_manifest_per_bundle::OneManifestPerBundle;
