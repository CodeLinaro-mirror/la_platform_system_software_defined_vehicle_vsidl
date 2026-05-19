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
use crate::util::write_bytes_to_file;
use anyhow::Result;
use serde_json::json;
use std::fs;

pub struct GenerateHealthConfigs;

impl GeneratorStepExecution for GenerateHealthConfigs {
    fn should_run(&self, state: &GeneratorToolState) -> bool {
        !state.apex_data.is_empty()
    }

    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        let output_path = state.cli.output_path.clone().unwrap_or_default();
        let handlebars = state.handlebars.as_ref().ok_or_else(|| {
            anyhow::anyhow!("Handlebars engine not initialized in GenerateHealthConfigs")
        })?;

        for data in &state.apex_data {
            if data.service_bundles.is_empty() {
                continue;
            }

            for sb in &data.service_bundles {
                if let (Some(_), Some(health_res)) = (&sb.health, sb.resources.get("health")) {
                    if health_res.src.is_none() {
                        let sb_dir = if data.short_name.is_empty() {
                            output_path.join(APEX_DIR).join(&sb.name)
                        } else {
                            output_path.join(APEX_DIR).join(&data.short_name).join(&sb.name)
                        };
                        fs::create_dir_all(&sb_dir)?;

                        let template_data = json!({
                            "year": data.year,
                            "sb": sb,
                        });

                        let content =
                            handlebars.render("service_bundle_health_config", &template_data)?;
                        write_bytes_to_file(
                            &content,
                            &sb_dir.join(&health_res.filename),
                            state.cli.android_bp_formatter,
                            state.cli.textproto_formatter,
                        )?;
                    }
                }
            }
        }

        Ok(())
    }
}
