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
use vsidl_v1::syntax::apex::ServiceBundleManifest;
use vsidl_v1_common::visitors::visitor::VsidlVisitor;

/// Enforces that a service bundle manifest has either `native_library` or `native_library_path` set, but not both.
#[derive(Debug, Default)]
pub struct ManifestNativeLibraryExclusive {
    finding_collector: FindingCollector,
}

impl_context_condition!(ManifestNativeLibraryExclusive);

impl VsidlVisitor for ManifestNativeLibraryExclusive {
    fn start_visit_service_bundle_manifest(&mut self, manifest: &ServiceBundleManifest) {
        if manifest.native_library.is_some() && manifest.native_library_path.is_some() {
            self.finding_collector.error(
                FindingId::ManifestNativeLibraryExclusive,
                format!(
                    "Service bundle manifest '{}' defines both 'native_library' and 'native_library_path'. Only one can be defined.",
                    manifest.name
                ),
                Some("Remove either 'native_library' or 'native_library_path'.".to_string()),
                vec![
                    manifest.native_library_span.clone().into_option(),
                    manifest.native_library_path_span.clone().into_option(),
                ],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context_condition::ContextCondition;
    use vsidl_v1_common::Catalog;

    #[test]
    fn test_both_defined_error() {
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "MyManifest".to_string();
        manifest.native_library = Some("libmy_service".to_string());
        manifest.native_library_path = Some("/path/to/lib".to_string());

        let mut apex = vsidl_v1::syntax::Apex::new();
        apex.service_bundle_manifest.push(manifest);

        let mut vsidl_entry = vsidl_v1::syntax::VsidlEntry::new();
        vsidl_entry.apex.push(apex);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut condition = ManifestNativeLibraryExclusive::default();
        condition.check_catalog(&catalog);

        assert!(condition.is_err());
        assert!(condition.any_finding_contains(
            crate::FindingSeverity::Error,
            "defines both 'native_library' and 'native_library_path'"
        ));
    }

    #[test]
    fn test_only_native_library_ok() {
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "MyManifest".to_string();
        manifest.native_library = Some("libmy_service".to_string());

        let mut apex = vsidl_v1::syntax::Apex::new();
        apex.service_bundle_manifest.push(manifest);

        let mut vsidl_entry = vsidl_v1::syntax::VsidlEntry::new();
        vsidl_entry.apex.push(apex);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut condition = ManifestNativeLibraryExclusive::default();
        condition.check_catalog(&catalog);

        assert!(condition.is_ok());
    }

    #[test]
    fn test_only_native_library_path_ok() {
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "MyManifest".to_string();
        manifest.native_library_path = Some("/path/to/lib".to_string());

        let mut apex = vsidl_v1::syntax::Apex::new();
        apex.service_bundle_manifest.push(manifest);

        let mut vsidl_entry = vsidl_v1::syntax::VsidlEntry::new();
        vsidl_entry.apex.push(apex);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut condition = ManifestNativeLibraryExclusive::default();
        condition.check_catalog(&catalog);

        assert!(condition.is_ok());
    }

    #[test]
    fn test_neither_defined_ok() {
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "MyManifest".to_string();

        let mut apex = vsidl_v1::syntax::Apex::new();
        apex.service_bundle_manifest.push(manifest);

        let mut vsidl_entry = vsidl_v1::syntax::VsidlEntry::new();
        vsidl_entry.apex.push(apex);

        let mut catalog = Catalog::new();
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        let mut condition = ManifestNativeLibraryExclusive::default();
        condition.check_catalog(&catalog);

        assert!(condition.is_ok());
    }
}
