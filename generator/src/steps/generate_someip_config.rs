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

use crate::generator::APEX_DIR;
use crate::generator_step::GeneratorStepExecution;
use crate::generator_tool_state::GeneratorToolState;
use anyhow::Result;
use protobuf::Message;
use std::path::Path;
use vsidl_v1::runtime_config::SomeipRuntimeConfig;

pub struct GenerateSomeipConfig;

impl GeneratorStepExecution for GenerateSomeipConfig {
    fn should_run(&self, state: &GeneratorToolState) -> bool {
        !state.cli.genrule() // Only run when generating genrules/configs
    }

    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        let catalog = &state.catalog;

        let someip_config = self.generate_some_ip_mapping(catalog)?;
        if someip_config.some_ip_mapping.is_empty() {
            return Ok(());
        }

        let bytes = someip_config.write_to_bytes()?;

        for apex_data in &state.apex_data {
            for sb in &apex_data.service_bundles {
                if let Some(res) = sb.resources.get("someip") {
                    let sb_dir = if apex_data.short_name.is_empty() {
                        state
                            .cli
                            .output_path
                            .clone()
                            .unwrap_or_default()
                            .join(APEX_DIR)
                            .join(&sb.name)
                    } else {
                        state
                            .cli
                            .output_path
                            .clone()
                            .unwrap_or_default()
                            .join(APEX_DIR)
                            .join(&apex_data.short_name)
                            .join(&sb.name)
                    };

                    let path = sb_dir.join(&res.filename);
                    std::fs::create_dir_all(path.parent().unwrap())?;
                    self.write_if_changed(&bytes, &path)?;
                }
            }
        }

        Ok(())
    }
}

impl GenerateSomeipConfig {
    fn write_if_changed(&self, bytes: &[u8], path: &Path) -> Result<()> {
        if let Ok(existing) = std::fs::read(path) {
            if existing == bytes {
                return Ok(());
            }
        }
        std::fs::write(path, bytes)?;
        Ok(())
    }

    fn generate_some_ip_mapping(
        &self,
        catalog: &vsidl_v1_parser::Catalog,
    ) -> Result<SomeipRuntimeConfig> {
        let mut someip_config = SomeipRuntimeConfig::new();
        for (_, vsidl_entry) in &catalog.catalog_vsidl_files {
            for someip_mapping in &vsidl_entry.some_ip_mapping {
                someip_config.some_ip_mapping.push(someip_mapping.clone())
            }
        }
        for vsidl_entry in &catalog.dependencies_vsidl_files {
            for someip_mapping in &vsidl_entry.some_ip_mapping {
                someip_config.some_ip_mapping.push(someip_mapping.clone())
            }
        }
        Ok(someip_config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vsidl_generator_test_utils::{build_catalog, build_catalog_soa};

    #[test]
    fn test_generate_vsidl_runtime_config_generates_expected_someip_mappings() {
        // GIVEN
        let catalog = build_catalog();

        // WHEN
        let someip_mapping = GenerateSomeipConfig
            .generate_some_ip_mapping(&catalog)
            .expect("Failed to generate someip mappings");

        // THEN
        assert_eq!(someip_mapping.some_ip_mapping.len(), 1);
    }

    #[test]
    fn test_generate_someip_runtime_config_soa_generates_expected_mappings() {
        // GIVEN
        let catalog = build_catalog_soa();

        // WHEN
        let someip_config = GenerateSomeipConfig
            .generate_some_ip_mapping(&catalog)
            .expect("Failed to generate someip mappings");

        // THEN
        assert_eq!(someip_config.some_ip_mapping.len(), 2);

        let sdv_mapping = someip_config
            .some_ip_mapping
            .iter()
            .find_map(|mapping| match &mapping.mapping_type {
                Some(vsidl_v1::someip::some_ip_mapping::Mapping_type::SdvTypeMapping(tm)) => {
                    if tm.unit_type.as_ref().is_some_and(|ut| {
                        ut.package_name == "com.android.sdv.sample.someip"
                            && ut.type_name == "CounterLoadSoa"
                    }) {
                        Some(tm)
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .expect(
                "Failed to find someip mapping for com.android.sdv.sample.someip.CounterLoadSoa",
            );

        assert_eq!(
            sdv_mapping.unit_type.as_ref().unwrap().package_name,
            "com.android.sdv.sample.someip"
        );
        assert_eq!(sdv_mapping.unit_type.as_ref().unwrap().type_name, "CounterLoadSoa");
        assert_eq!(sdv_mapping.someip_service_id, 0x14);
        assert_eq!(sdv_mapping.version_major, 0x1);
        assert_eq!(sdv_mapping.version_minor, 0x0);

        let soa_mapping = sdv_mapping
            .service_oriented_mapping
            .as_ref()
            .expect("Failed to get service_oriented_mapping");

        let Some(vsidl_v1::someip::some_ip_mapping::sdv_type_mapping::service_oriented_mapping::Soa_mapping_type::PublicationMapping(publication_mapping)) =
            &soa_mapping.soa_mapping_type
        else {
            panic!("Expected PublicationMapping")
        };

        assert_eq!(publication_mapping.topic_mapping.len(), 1);
        let topic_mapping = &publication_mapping.topic_mapping[0];

        assert_eq!(topic_mapping.topic, "soa-topic");
        assert_eq!(topic_mapping.instance_id, 0x1);

        assert_eq!(topic_mapping.fire_and_forget_method.len(), 1);
        let ff_method = topic_mapping
            .fire_and_forget_method
            .first()
            .expect("Failed to get fire_and_forget_method");
        assert_eq!(ff_method.service_id, 0x3701);
        assert_eq!(ff_method.instance_id, 0x1000);
        assert_eq!(ff_method.version_major, 0x1);
        assert_eq!(ff_method.version_minor, 0x0);
        assert_eq!(ff_method.method_id, 0x1000);
    }
}
