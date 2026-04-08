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

pub struct GenerateAuthzConfigs;

impl GeneratorStepExecution for GenerateAuthzConfigs {
    fn should_run(&self, state: &GeneratorToolState) -> bool {
        !state.apex_data.is_empty()
    }

    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        let output_path = state.cli.output_path.clone().unwrap_or_default();

        for data in &state.apex_data {
            if data.service_bundles.is_empty() {
                continue;
            }

            if data.use_permissions {
                let permissions_dir = if data.short_name.is_empty() {
                    output_path.join("configs/permissions")
                } else {
                    output_path.join("configs/permissions").join(&data.short_name)
                };
                self.generate_permissions_files(&permissions_dir, state, data)?;
            } else {
                let config_dir = if data.short_name.is_empty() {
                    output_path.join(CONFIGS_DIR).join("acls")
                } else {
                    output_path.join(CONFIGS_DIR).join("acls").join(&data.short_name)
                };
                self.generate_acl_files(&config_dir, state, data)?;
            }
        }

        Ok(())
    }
}

impl GenerateAuthzConfigs {
    fn generate_acl_files(
        &self,
        config_dir: &std::path::Path,
        state: &GeneratorToolState,
        data: &crate::rust::steps::apex_data::ApexData,
    ) -> Result<()> {
        fs::create_dir_all(config_dir)?;
        let handlebars = state.handlebars.as_ref().unwrap();

        let bp_content = handlebars.render("acls_android_bp", data)?;
        write_bytes_to_file(
            &bp_content,
            &config_dir.join("Android.bp"),
            state.cli.android_bp_formatter,
            state.cli.textproto_formatter,
        )?;

        let acl_file_name = format!("{}_acls.textproto", data.package_name);
        let acl_content = handlebars.render("service_bundles_acls", data)?;
        write_bytes_to_file(
            &acl_content,
            &config_dir.join(acl_file_name),
            state.cli.android_bp_formatter,
            state.cli.textproto_formatter,
        )?;

        Ok(())
    }

    fn generate_permissions_files(
        &self,
        config_dir: &std::path::Path,
        state: &GeneratorToolState,
        data: &crate::rust::steps::apex_data::ApexData,
    ) -> Result<()> {
        fs::create_dir_all(config_dir)?;
        let handlebars = state.handlebars.as_ref().unwrap();

        let bp_content = handlebars.render("permissions_android_bp", data)?;
        write_bytes_to_file(
            &bp_content,
            &config_dir.join("Android.bp"),
            state.cli.android_bp_formatter,
            state.cli.textproto_formatter,
        )?;

        for sb in &data.service_bundles {
            let authz_res = sb.resources.get("authz").unwrap();
            if authz_res.src.is_some() {
                continue;
            }

            let content = if let Some(bundle_perms) = data.permissions.get(&sb.full_name) {
                let mut template_data = json!(bundle_perms);
                template_data.as_object_mut().unwrap().insert("year".to_string(), json!(data.year));
                handlebars.render("service_bundle_permissions", &template_data)?
            } else {
                let empty_perms = json!({
                    "year": data.year,
                    "publishers": [],
                    "subscribers": [],
                    "servers": [],
                    "clients": [],
                });
                handlebars.render("service_bundle_permissions", &empty_perms)?
            };

            write_bytes_to_file(
                &content,
                &config_dir.join(&authz_res.filename),
                state.cli.android_bp_formatter,
                state.cli.textproto_formatter,
            )?;
        }

        Ok(())
    }
}
