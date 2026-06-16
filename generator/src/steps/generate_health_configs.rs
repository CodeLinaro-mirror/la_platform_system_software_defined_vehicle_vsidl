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
use health_api::health_config::ServiceBundleHealthConfiguration;
use protobuf::text_format::parse_from_str;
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

        for apex in &state.apex_data {
            if apex.service_bundles.is_empty() {
                continue;
            }

            for sb in &apex.service_bundles {
                if let (Some(_), Some(health_res)) = (&sb.health, sb.resources.get("health")) {
                    if health_res.src.is_none() {
                        let sb_dir = output_path.join(APEX_DIR).join(&apex.name).join(&sb.name);
                        fs::create_dir_all(&sb_dir)?;

                        let template_data = json!({
                            "year": apex.year,
                            "sb": sb,
                        });

                        let content =
                            handlebars.render("service_bundle_health_config", &template_data)?;

                        let file_path = sb_dir.join(&health_res.filename);

                        if let Err(e) = parse_from_str::<ServiceBundleHealthConfiguration>(&content)
                        {
                            eprintln!(
                                "WARNING: Failed to parse generated {}: {}",
                                file_path.display(),
                                e
                            );
                        }

                        if !state.cli.genrule() {
                            write_bytes_to_file(
                                &content,
                                &file_path,
                                state.cli.android_bp_formatter,
                                state.cli.textproto_formatter,
                            )?;
                        }
                    }
                }
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_invalid_health_config_triggers_validation() {
        // Assert that malformed configurations will trigger the parser error.
        let invalid_content = "invalid_field_that_does_not_exist: 123";
        let result = parse_from_str::<ServiceBundleHealthConfiguration>(invalid_content);
        assert!(result.is_err(), "Validation should fail on malformed structures");
    }
}
