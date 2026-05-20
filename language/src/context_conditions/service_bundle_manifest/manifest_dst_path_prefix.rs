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
use vsidl_v1::syntax::{Resource, apex::ServiceBundleManifest};
use vsidl_v1_common::visitors::visitor::VsidlVisitor;

#[derive(Debug, Default)]
pub struct ManifestDstPathPrefix {
    finding_collector: FindingCollector,
    current_manifest_name: Option<String>,
}

impl_context_condition!(ManifestDstPathPrefix);

impl VsidlVisitor for ManifestDstPathPrefix {
    fn start_visit_service_bundle_manifest(&mut self, node: &ServiceBundleManifest) {
        self.current_manifest_name = Some(node.name.clone());
    }

    fn start_visit_resource(&mut self, resource: &Resource) {
        if let Some(dst_path) = resource.dst.as_ref() {
            if !dst_path.is_empty() && !dst_path.starts_with("etc/") {
                let manifest_name = self.current_manifest_name.as_deref().unwrap_or("unknown");
                self.finding_collector.error(
                    FindingId::ManifestDstPathPrefix,
                    format!(
                        "Service bundle manifest '{}' specifies a 'dst' path that does not start with 'etc/': '{}'",
                        manifest_name,
                        dst_path
                    ),
                    Some(format!("Path '{}' must start with 'etc/'", dst_path)),
                    vec![resource.dst_span.clone().into_option()],
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ContextCondition;
    use crate::FindingSeverity;
    use std::path::PathBuf;
    use vsidl_v1::syntax::Apex;
    use vsidl_v1::syntax::VsidlEntry;
    use vsidl_v1::syntax::apex::ServiceBundleManifest;
    use vsidl_v1_common::Catalog;

    #[test]
    fn test_manifest_dst_prefix_error() {
        // GIVEN a catalog with a manifest specifying a dst path without etc/ prefix
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut apex = Apex::new();
        apex.name = "my_apex".to_string();
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "MyService".to_string();
        manifest.service_bundle = "MyService".to_string();

        let mut resource = Resource::new();
        resource.dst = Some("config/one.json".to_string());
        manifest.orchestration = protobuf::MessageField::some(resource);

        apex.service_bundle_manifest.push(manifest);
        vsidl_entry.apex.push(apex);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        // WHEN executing context condition
        let mut check = ManifestDstPathPrefix::default();
        check.check_catalog(&catalog);

        // THEN should have found error
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "specifies a 'dst' path that does not start with 'etc/': 'config/one.json'"
        ));
    }

    #[test]
    fn test_manifest_dst_prefix_ok() {
        // GIVEN a catalog with a manifest specifying a dst path with etc/ prefix
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut apex = Apex::new();
        apex.name = "my_apex".to_string();
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "MyService".to_string();
        manifest.service_bundle = "MyService".to_string();

        let mut resource = Resource::new();
        resource.dst = Some("etc/one.json".to_string());
        manifest.orchestration = protobuf::MessageField::some(resource);

        apex.service_bundle_manifest.push(manifest);
        vsidl_entry.apex.push(apex);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        // WHEN executing context condition
        let mut check = ManifestDstPathPrefix::default();
        check.check_catalog(&catalog);

        // THEN should be ok
        assert!(check.is_ok());
    }
}
