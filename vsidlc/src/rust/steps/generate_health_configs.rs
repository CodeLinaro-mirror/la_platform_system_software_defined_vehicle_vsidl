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

use crate::rust::generator::CONFIGS_DIR;
use crate::rust::generator_step::GeneratorStepExecution;
use crate::rust::generator_tool_state::GeneratorToolState;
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
        let configs_dir = output_path.join(CONFIGS_DIR).join("health");
        let handlebars = state.handlebars.as_ref().ok_or_else(|| {
            anyhow::anyhow!("Handlebars engine not initialized in GenerateHealthConfigs")
        })?;

        for data in &state.apex_data {
            if data.service_bundles.is_empty() {
                continue;
            }

            let health_dir = if data.short_name.is_empty() {
                configs_dir.clone()
            } else {
                configs_dir.join(&data.short_name)
            };

            fs::create_dir_all(&health_dir)?;

            let bp_content = handlebars.render("health_android_bp", data)?;
            write_bytes_to_file(
                &bp_content,
                &health_dir.join("Android.bp"),
                state.cli.android_bp_formatter,
                state.cli.textproto_formatter,
            )?;

            for sb in &data.service_bundles {
                if let (Some(_), Some(health_res)) = (&sb.health, sb.resources.get("health")) {
                    if health_res.src.is_none() {
                        let template_data = json!({
                            "year": data.year,
                            "sb": sb,
                        });

                        let content =
                            handlebars.render("service_bundle_health_config", &template_data)?;
                        write_bytes_to_file(
                            &content,
                            &health_dir.join(&health_res.filename),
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
