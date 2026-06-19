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
use crate::steps::apex_data::ApexData;
use crate::util::write_bytes_to_file;
use anyhow::Result;
use protobuf::text_format::parse_from_str;
use sdv_authz_policy_proto_rust::authz_policy::AuthzPolicy;
use serde_json::json;
use std::fs;
use std::path::Path;

pub struct GenerateAuthzConfigs;

impl GeneratorStepExecution for GenerateAuthzConfigs {
    fn should_run(&self, state: &GeneratorToolState) -> bool {
        !state.apex_data.is_empty()
    }

    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        let output_path = state.cli.output_path.clone().unwrap_or_default();

        for apex in &state.apex_data {
            if apex.service_bundles.is_empty() {
                continue;
            }

            if apex.use_permissions {
                self.generate_permissions_files(&output_path, state, apex)?;
            } else {
                let apex_dir = output_path.join(APEX_DIR).join(&apex.name);
                self.generate_acl_files(&apex_dir, state, apex)?;
            }
        }

        Ok(())
    }
}

impl GenerateAuthzConfigs {
    fn generate_acl_files(
        &self,
        apex_dir: &Path,
        state: &GeneratorToolState,
        apex: &ApexData,
    ) -> Result<()> {
        fs::create_dir_all(apex_dir)?;
        let handlebars = state.handlebars.as_ref().unwrap();

        let acl_file_name = format!("{}_acls.textproto", apex.name);
        let acl_content = handlebars.render("service_bundles_acls", apex)?;
        write_bytes_to_file(
            &acl_content,
            &apex_dir.join(acl_file_name),
            state.cli.android_bp_formatter,
            state.cli.textproto_formatter,
        )?;

        Ok(())
    }

    fn generate_permissions_files(
        &self,
        output_path: &Path,
        state: &GeneratorToolState,
        apex: &ApexData,
    ) -> Result<()> {
        let handlebars = state.handlebars.as_ref().unwrap();

        for sb in &apex.service_bundles {
            let authz_res = sb.resources.get("authz").unwrap();
            if authz_res.src.is_some() {
                continue;
            }

            let sb_dir = output_path.join(APEX_DIR).join(&apex.name).join(&sb.name);
            fs::create_dir_all(&sb_dir)?;

            let content = if let Some(bundle_perms) = apex.permissions.get(&sb.full_name) {
                let mut template_data = json!(bundle_perms);
                template_data.as_object_mut().unwrap().insert("year".to_string(), json!(apex.year));
                handlebars.render("service_bundle_permissions", &template_data)?
            } else {
                let empty_perms = json!({
                    "year": apex.year,
                    "publishers": [],
                    "subscribers": [],
                    "servers": [],
                    "clients": [],
                });
                handlebars.render("service_bundle_permissions", &empty_perms)?
            };
            let file_path = sb_dir.join(&authz_res.filename);

            if let Err(e) = parse_from_str::<AuthzPolicy>(&content) {
                eprintln!("WARNING: Failed to parse generated {}: {}", file_path.display(), e);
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

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_invalid_authz_config_triggers_validation() {
        // Assert that malformed configurations will trigger the parser error.
        let invalid_content = "invalid_field_that_does_not_exist: 123";
        let result = parse_from_str::<AuthzPolicy>(invalid_content);
        assert!(result.is_err(), "Validation should fail on malformed structures");
    }
}
