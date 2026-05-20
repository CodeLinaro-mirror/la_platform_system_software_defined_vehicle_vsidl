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
use std::collections::HashMap;
use vsidl_v1::span::Span;
use vsidl_v1::syntax::{Apex, Resource, VsidlEntry};
use vsidl_v1_common::{Catalog, VsidlVisitor};

#[derive(Debug, Default)]
pub struct ManifestDstPathUnique {
    finding_collector: FindingCollector,
    // Maps APEX FQN to (dst path -> list of spans)
    apex_to_dst_paths: HashMap<String, HashMap<String, Vec<Option<Span>>>>,
    current_package: Option<String>,
    current_apex_fqn: Option<String>,
}

impl_context_condition!(ManifestDstPathUnique);

impl VsidlVisitor for ManifestDstPathUnique {
    fn start_visit_vsidl_entry(&mut self, node: &VsidlEntry) {
        self.current_package = Some(node.package.clone());
    }

    fn start_visit_apex(&mut self, node: &Apex) {
        let package = self.current_package.as_deref().unwrap_or("");
        self.current_apex_fqn = Some(format!("{}.{}", package, node.name));
    }

    fn start_visit_resource(&mut self, resource: &Resource) {
        if let Some(apex_fqn) = &self.current_apex_fqn {
            if let Some(dst_path) = resource.dst.as_ref() {
                if !dst_path.is_empty() {
                    self.apex_to_dst_paths
                        .entry(apex_fqn.clone())
                        .or_default()
                        .entry(dst_path.clone())
                        .or_default()
                        .push(resource.dst_span.clone().into_option());
                }
            }
        }
    }

    fn end_visit_catalog(&mut self, _node: &Catalog) {
        for (apex_fqn, dst_paths) in &self.apex_to_dst_paths {
            for (dst_path, spans) in dst_paths {
                if spans.len() > 1 {
                    self.finding_collector.error(
                        FindingId::ManifestDstPathUnique,
                        format!(
                            "Destination path '{}' is used multiple times in APEX '{}'",
                            dst_path, apex_fqn
                        ),
                        Some(format!("Duplicate destination path '{}'", dst_path)),
                        spans.clone(),
                    );
                }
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
    fn test_manifest_dst_clash_error() {
        // GIVEN a catalog with two resources in the same APEX using same dst path
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut apex = Apex::new();
        apex.name = "my_apex".to_string();

        let mut manifest1 = ServiceBundleManifest::new();
        manifest1.name = "ServiceOne".to_string();
        let mut res1 = Resource::new();
        res1.dst = Some("etc/config.json".to_string());
        manifest1.orchestration = protobuf::MessageField::some(res1);
        apex.service_bundle_manifest.push(manifest1);

        let mut manifest2 = ServiceBundleManifest::new();
        manifest2.name = "ServiceTwo".to_string();
        let mut res2 = Resource::new();
        res2.dst = Some("etc/config.json".to_string());
        manifest2.health = protobuf::MessageField::some(res2);
        apex.service_bundle_manifest.push(manifest2);

        vsidl_entry.apex.push(apex);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        // WHEN executing context condition
        let mut check = ManifestDstPathUnique::default();
        check.check_catalog(&catalog);

        // THEN should have found error
        assert!(check.is_err());
        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "Destination path 'etc/config.json' is used multiple times in APEX 'com.google.sdv.my_apex'"
        ));
    }

    #[test]
    fn test_manifest_dst_unique_ok() {
        // GIVEN a catalog with unique dst paths in an APEX
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut apex = Apex::new();
        apex.name = "my_apex".to_string();

        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "MyService".to_string();
        manifest.service_bundle = "MyService".to_string();

        let mut res1 = Resource::new();
        res1.dst = Some("etc/orch.json".to_string());
        manifest.orchestration = protobuf::MessageField::some(res1);

        let mut res2 = Resource::new();
        res2.dst = Some("etc/health.json".to_string());
        manifest.health = protobuf::MessageField::some(res2);

        apex.service_bundle_manifest.push(manifest);
        vsidl_entry.apex.push(apex);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        // WHEN executing context condition
        let mut check = ManifestDstPathUnique::default();
        check.check_catalog(&catalog);

        // THEN should be ok
        assert!(check.is_ok());
    }
}
