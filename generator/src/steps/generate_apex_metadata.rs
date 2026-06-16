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
use protobuf::text_format::parse_from_str;
use sdv_service_bundles_manifest::sdv_service_bundles_manifest::SdvServiceBundleManifest;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct GenerateApexMetadata;

impl GeneratorStepExecution for GenerateApexMetadata {
    fn should_run(&self, state: &GeneratorToolState) -> bool {
        !state.apex_data.is_empty()
    }

    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        let output_path = state.cli.output_path.clone().unwrap_or_default();
        let apex_dir_base = output_path.join(APEX_DIR);
        let handlebars = state.handlebars.as_ref().unwrap();

        for apex in &state.apex_data {
            let apex_dir = apex_dir_base.join(&apex.name);

            fs::create_dir_all(&apex_dir)?;

            if !state.cli.genrule() {
                let created_private = self.create_private_key(&apex.name, &apex_dir)?;
                let pubkey_path = apex_dir.join(format!("{}.avbpubkey", apex.name));
                if created_private || !pubkey_path.exists() {
                    self.extract_public_key(&apex.name, &apex_dir)?;
                }
            }

            let templates = [
                ("apex_android_bp", "Android.bp"),
                ("apex_manifest_json", "apex_manifest.json"),
                ("file_contexts", "file_contexts"),
                ("linker_config_json", "linker.config.json"),
                ("sdv_service_bundles_manifest", "sdv_service_bundles_manifest.textproto"),
            ];

            let mut apex_context = serde_json::to_value(apex)?;
            if let Some(obj) = apex_context.as_object_mut() {
                obj.insert("genrule".to_string(), json!(state.cli.genrule()));
                obj.insert(
                    "catalog_module_name".to_string(),
                    json!(state.main_genrule_name.clone().unwrap_or_default()),
                );
            }

            for (template, filename) in templates {
                let content = handlebars.render(template, &apex_context)?;
                let file_path = apex_dir.join(filename);

                if template == "sdv_service_bundles_manifest" {
                    if let Err(e) = parse_from_str::<SdvServiceBundleManifest>(&content) {
                        eprintln!(
                            "WARNING: Failed to parse generated {}: {}",
                            file_path.display(),
                            e
                        );
                    }
                }

                if template == "apex_android_bp" || !state.cli.genrule() {
                    write_bytes_to_file(
                        &content,
                        &file_path,
                        state.cli.android_bp_formatter,
                        state.cli.textproto_formatter,
                    )?;
                }
            }

            // Generate subfolder Android.bp for each service bundle
            for sb in &apex.service_bundles {
                let sb_dir = apex_dir.join(&sb.name);
                fs::create_dir_all(&sb_dir)?;

                let template_data = json!({
                    "year": apex.year,
                    "apex_name": apex.name,
                    "sb": sb,
                    "use_permissions": apex.use_permissions,
                    "genrule": state.cli.genrule(),
                    "catalog_module_name": state.main_genrule_name.clone().unwrap_or_default(),
                });

                let content =
                    handlebars.render("service_bundle_configs_android_bp", &template_data)?;
                write_bytes_to_file(
                    &content,
                    &sb_dir.join("Android.bp"),
                    state.cli.android_bp_formatter,
                    state.cli.textproto_formatter,
                )?;
            }
        }

        Ok(())
    }
}

impl GenerateApexMetadata {
    fn create_private_key(&self, package_name: &str, apex_dir: &Path) -> Result<bool> {
        let key_name = format!("{}.pem", package_name);
        let key_path = apex_dir.join(&key_name);
        if key_path.exists() {
            return Ok(false);
        }

        let output = Command::new("openssl")
            .current_dir(apex_dir)
            .arg("genrsa")
            .arg("-out")
            .arg(key_name)
            .arg("4096")
            .output()?;
        if !output.status.success() {
            anyhow::bail!("Failed to generate private key: {:?}", output);
        }
        Ok(true)
    }

    fn extract_public_key(&self, package_name: &str, apex_dir: &Path) -> Result<()> {
        let avbtool_binary = self.find_binary("avbtool")?;
        let output = Command::new(avbtool_binary)
            .arg("extract_public_key")
            .arg("--key")
            .arg(apex_dir.join(format!("{}.pem", package_name)))
            .arg("--output")
            .arg(apex_dir.join(format!("{}.avbpubkey", package_name)))
            .output()?;
        if !output.status.success() {
            anyhow::bail!("Failed to extract public key: {:?}", output);
        }
        Ok(())
    }

    fn find_binary(&self, name: &str) -> Result<PathBuf> {
        let mut current_exe = std::env::current_exe()?;
        current_exe.pop();
        let paths = std::env::var_os("PATH").unwrap();
        for mut path in std::iter::once(current_exe.clone()).chain(std::env::split_paths(&paths)) {
            path.push(name);
            if path.exists() {
                return Ok(path);
            }
        }
        anyhow::bail!(
            "could not find '{}' in the directory of the binary ({}) or in $PATH ({})",
            name,
            current_exe.to_string_lossy(),
            paths.to_string_lossy(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_invalid_sdv_service_bundles_manifest_triggers_validation() {
        // Assert that malformed configurations will trigger the parser error.
        let invalid_content = "invalid_field_that_does_not_exist: 123";
        let result = parse_from_str::<SdvServiceBundleManifest>(invalid_content);
        assert!(result.is_err(), "Validation should fail on malformed structures");
    }
}
