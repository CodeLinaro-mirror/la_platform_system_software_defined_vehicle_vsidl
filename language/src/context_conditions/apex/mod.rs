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

mod name_convention;
pub use name_convention::ApexNameConvention;
mod name_unique;
pub use name_unique::ApexNameUnique;
mod service_bundle_in_apex;
pub use service_bundle_in_apex::ServiceBundleInApex;
mod manifest_native_library_exclusive;
pub use manifest_native_library_exclusive::ManifestNativeLibraryExclusive;
mod prebuilt_etc_naming;
pub use prebuilt_etc_naming::PrebuiltEtcNaming;
