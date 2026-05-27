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
        Ok(someip_config)
    }
}
