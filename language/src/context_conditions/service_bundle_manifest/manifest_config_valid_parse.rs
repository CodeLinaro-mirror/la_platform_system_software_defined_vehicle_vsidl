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
use health_api::health_config::ServiceBundleHealthConfiguration;
use protobuf::text_format::parse_from_str;
use sdv_authz_policy_proto_rust::authz_policy::AuthzPolicy;
use sdv_orch_dist_config_proto::service_bundle_config::ServiceBundleConfig;
use std::path::PathBuf;
use vsidl_v1::syntax::{Apex, Resource, apex::ServiceBundleManifest};
use vsidl_v1_common::{Catalog, VsidlVisitor};

#[derive(Debug, Default)]
pub struct ManifestConfigValidParse {
    finding_collector: FindingCollector,
    catalog_path: Option<PathBuf>,
    current_apex_name: Option<String>,
}

impl_context_condition!(ManifestConfigValidParse);

impl VsidlVisitor for ManifestConfigValidParse {
    fn start_visit_catalog(&mut self, catalog: &Catalog) {
        self.catalog_path = catalog.catalog_path.clone();
    }

    fn start_visit_apex(&mut self, node: &Apex) {
        self.current_apex_name = Some(node.name.clone());
    }

    fn start_visit_service_bundle_manifest(&mut self, node: &ServiceBundleManifest) {
        self.check_resource(&node.orchestration, node, "orchestration");
        self.check_resource(&node.authz, node, "authz");
        self.check_resource(&node.health, node, "health");
    }
}

impl ManifestConfigValidParse {
    fn check_resource(
        &mut self,
        resource_field: &protobuf::MessageField<Resource>,
        manifest: &ServiceBundleManifest,
        config_type: &str,
    ) {
        let Some(resource) = resource_field.as_ref() else {
            return;
        };

        let Some(src_path) = resource.src.as_ref() else {
            return;
        };

        if src_path.is_empty() {
            return;
        }

        let path = if let Some(root) = &self.catalog_path {
            root.join(src_path)
        } else {
            PathBuf::from(src_path)
        };

        let content = match std::fs::read_to_string(&path) {
            Ok(c) => c,
            Err(_) => return, // ManifestSrcPathExists handles missing files
        };

        let parse_result = match config_type {
            "orchestration" => parse_from_str::<ServiceBundleConfig>(&content).map(|_| ()),
            "authz" => parse_from_str::<AuthzPolicy>(&content).map(|_| ()),
            "health" => parse_from_str::<ServiceBundleHealthConfiguration>(&content).map(|_| ()),
            _ => Ok(()),
        };

        if let Err(e) = parse_result {
            let manifest_name = manifest.name.clone();
            let apex_name = self.current_apex_name.as_deref().unwrap_or("unknown");

            self.finding_collector.warn(
                FindingId::ManifestConfigParseWarning,
                format!(
                    "Syntax errors in '{}' ({} config for manifest '{}' in APEX '{}') will prevent the configuration from being applied on-device.",
                    src_path, config_type, manifest_name, apex_name
                ),
                Some(format!(
                    "Unparseable file will be rejected on-device, leading to runtime errors. Error: {}",
                    e
                )),
                vec![resource.src_span.clone().into_option()],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ContextCondition;
    use crate::FindingSeverity;
    use std::fs::File;
    use std::io::Write;
    use std::path::PathBuf;
    use tempfile::tempdir;
    use vsidl_v1::syntax::VsidlEntry;

    fn create_test_catalog(
        dir_path: PathBuf,
        manifest_name: &str,
        config_type: &str,
        file_name: &str,
    ) -> Catalog {
        let mut catalog = Catalog::new();
        catalog.catalog_path = Some(dir_path);
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "com.google.sdv".to_string();

        let mut apex = Apex::new();
        apex.name = "my_apex".to_string();
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = manifest_name.to_string();
        manifest.service_bundle = manifest_name.to_string();

        let mut resource = Resource::new();
        resource.src = Some(file_name.to_string());
        match config_type {
            "orchestration" => manifest.orchestration = protobuf::MessageField::some(resource),
            "authz" => manifest.authz = protobuf::MessageField::some(resource),
            "health" => manifest.health = protobuf::MessageField::some(resource),
            _ => panic!("Unknown config type"),
        }

        apex.service_bundle_manifest.push(manifest);
        vsidl_entry.apex.push(apex);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));
        catalog
    }

    #[test]
    fn test_valid_orchestration_config() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("orch.textproto");
        let mut file = File::create(&file_path).unwrap();
        writeln!(file, "groups: {{ name: 'my_group' }}").unwrap();

        let catalog = create_test_catalog(
            dir.path().to_path_buf(),
            "MyService",
            "orchestration",
            "orch.textproto",
        );

        let mut check = ManifestConfigValidParse::default();
        check.check_catalog(&catalog);

        assert!(check.is_ok());
    }

    #[test]
    fn test_invalid_orchestration_config() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("orch.textproto");
        let mut file = File::create(&file_path).unwrap();
        writeln!(file, "invalid_field: 123").unwrap();

        let catalog = create_test_catalog(
            dir.path().to_path_buf(),
            "MyService",
            "orchestration",
            "orch.textproto",
        );

        let mut check = ManifestConfigValidParse::default();
        check.check_catalog(&catalog);

        assert!(check.has_findings());
        assert!(check.any_finding_contains(
            FindingSeverity::Warn,
            "Syntax errors in 'orch.textproto' (orchestration config for manifest 'MyService' in APEX 'my_apex') will prevent the configuration from being applied on-device."
        ));
    }

    #[test]
    fn test_valid_authz_config() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("authz.textproto");
        let mut file = File::create(&file_path).unwrap();
        writeln!(file, "acls: {{ name: 'my_acl' }}").unwrap();

        let catalog =
            create_test_catalog(dir.path().to_path_buf(), "MyService", "authz", "authz.textproto");

        let mut check = ManifestConfigValidParse::default();
        check.check_catalog(&catalog);

        assert!(check.is_ok());
    }

    #[test]
    fn test_invalid_authz_config() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("authz.textproto");
        let mut file = File::create(&file_path).unwrap();
        writeln!(file, "garbage content").unwrap();

        let catalog =
            create_test_catalog(dir.path().to_path_buf(), "MyService", "authz", "authz.textproto");

        let mut check = ManifestConfigValidParse::default();
        check.check_catalog(&catalog);

        assert!(check.has_findings());
        assert!(check.any_finding_contains(
            FindingSeverity::Warn,
            "Syntax errors in 'authz.textproto' (authz config for manifest 'MyService' in APEX 'my_apex') will prevent the configuration from being applied on-device."
        ));
    }

    #[test]
    fn test_valid_health_config() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("health.textproto");
        let mut file = File::create(&file_path).unwrap();
        writeln!(file, "health: {{ period_ms: 1000 }}").unwrap();

        let catalog = create_test_catalog(
            dir.path().to_path_buf(),
            "MyService",
            "health",
            "health.textproto",
        );

        let mut check = ManifestConfigValidParse::default();
        check.check_catalog(&catalog);

        assert!(check.is_ok());
    }

    #[test]
    fn test_invalid_health_config() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("health.textproto");
        let mut file = File::create(&file_path).unwrap();
        writeln!(file, "{{{{ malformed: }}").unwrap();

        let catalog = create_test_catalog(
            dir.path().to_path_buf(),
            "MyService",
            "health",
            "health.textproto",
        );

        let mut check = ManifestConfigValidParse::default();
        check.check_catalog(&catalog);

        assert!(check.has_findings());
        assert!(check.any_finding_contains(
            FindingSeverity::Warn,
            "Syntax errors in 'health.textproto' (health config for manifest 'MyService' in APEX 'my_apex') will prevent the configuration from being applied on-device."
        ));
    }

    #[test]
    fn test_ignore_missing_file() {
        let dir = tempdir().unwrap();
        let catalog = create_test_catalog(
            dir.path().to_path_buf(),
            "MyService",
            "orchestration",
            "missing.textproto",
        );

        let mut check = ManifestConfigValidParse::default();
        check.check_catalog(&catalog);

        // Missing file should be ignored by THIS check (ManifestSrcPathExists handles it)
        assert!(check.is_ok());
    }
}
