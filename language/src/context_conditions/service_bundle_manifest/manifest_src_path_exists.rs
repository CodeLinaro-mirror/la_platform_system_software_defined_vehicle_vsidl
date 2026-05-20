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
use std::path::PathBuf;
use vsidl_v1::syntax::{Apex, Resource, apex::ServiceBundleManifest};
use vsidl_v1_common::{Catalog, VsidlVisitor};

#[derive(Debug, Default)]
pub struct ManifestSrcPathExists {
    finding_collector: FindingCollector,
    catalog_path: Option<PathBuf>,
    current_apex_name: Option<String>,
    current_manifest_name: Option<String>,
}

impl_context_condition!(ManifestSrcPathExists);

impl VsidlVisitor for ManifestSrcPathExists {
    fn start_visit_catalog(&mut self, catalog: &Catalog) {
        self.catalog_path = catalog.catalog_path.clone();
    }

    fn start_visit_apex(&mut self, node: &Apex) {
        self.current_apex_name = Some(node.name.clone());
    }

    fn start_visit_service_bundle_manifest(&mut self, node: &ServiceBundleManifest) {
        self.current_manifest_name = Some(node.name.clone());
    }

    fn start_visit_resource(&mut self, resource: &Resource) {
        let Some(src_path) = resource.src.as_ref() else {
            // No src path specified, nothing to check.
            return;
        };

        if src_path.is_empty() {
            // Empty src path, nothing to check.
            return;
        }

        let path = if let Some(root) = &self.catalog_path {
            root.join(src_path)
        } else {
            PathBuf::from(src_path)
        };

        if path.exists() {
            // Path exists, validation passed.
            return;
        }

        let manifest_name = self.current_manifest_name.as_deref().unwrap_or("unknown");
        let apex_name = self.current_apex_name.as_deref().unwrap_or("unknown");

        self.finding_collector.error(
            FindingId::ManifestSrcPathExists,
            format!(
                "Service bundle manifest '{}' in APEX '{}' specifies a non-existent 'src' path: '{}'",
                manifest_name, apex_name, src_path
            ),
            Some(format!("Path '{}' does not exist", src_path)),
            vec![resource.src_span.clone().into_option()],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ContextCondition;
    use crate::FindingSeverity;
    use std::fs::File;
    use std::path::PathBuf;
    use tempfile::tempdir;
    use vsidl_v1::syntax::Apex;
    use vsidl_v1::syntax::VsidlEntry;
    use vsidl_v1::syntax::apex::ServiceBundleManifest;
    use vsidl_v1_common::Catalog;

    #[test]
    fn test_manifest_src_not_exists_error() {
        // GIVEN a catalog with a manifest specifying a non-existent src path in orchestration
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut apex = Apex::new();
        apex.name = "my_apex".to_string();
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "MyService".to_string();
        manifest.service_bundle = "MyService".to_string();

        let mut resource = Resource::new();
        resource.src = Some("non_existent_file.json".to_string());
        manifest.orchestration = protobuf::MessageField::some(resource);

        apex.service_bundle_manifest.push(manifest);
        vsidl_entry.apex.push(apex);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        // WHEN executing context condition
        let mut check = ManifestSrcPathExists::default();
        check.check_catalog(&catalog);

        // THEN should have found error
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "Service bundle manifest 'MyService' in APEX 'my_apex' specifies a non-existent 'src' path: 'non_existent_file.json'"
        ));
    }

    #[test]
    fn test_manifest_src_exists_ok() {
        // GIVEN a temporary directory with a file
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("config.json");
        File::create(&file_path).unwrap();

        // GIVEN a catalog with a manifest referencing this file
        let mut catalog = Catalog::new();
        catalog.catalog_path = Some(dir.path().to_path_buf());
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut apex = Apex::new();
        apex.name = "my_apex".to_string();
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "MyService".to_string();
        manifest.service_bundle = "MyService".to_string();

        let mut resource = Resource::new();
        resource.src = Some("config.json".to_string());
        manifest.health = protobuf::MessageField::some(resource);

        apex.service_bundle_manifest.push(manifest);
        vsidl_entry.apex.push(apex);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        // WHEN executing context condition
        let mut check = ManifestSrcPathExists::default();
        check.check_catalog(&catalog);

        // THEN should be ok
        assert!(check.is_ok());
    }
}
