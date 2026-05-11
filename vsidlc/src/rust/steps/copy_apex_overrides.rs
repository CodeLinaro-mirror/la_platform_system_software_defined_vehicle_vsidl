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

use crate::rust::generator::{APEX_DIR, CONFIGS_DIR};
use crate::rust::generator_step::GeneratorStepExecution;
use crate::rust::generator_tool_state::GeneratorToolState;
use anyhow::Result;
use std::fs;
use std::path::Path;

pub struct CopyApexOverrides;

impl GeneratorStepExecution for CopyApexOverrides {
    fn should_run(&self, state: &GeneratorToolState) -> bool {
        !state.apex_data.is_empty()
    }

    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        let output_path = state.cli.output_path.clone().unwrap_or_default();
        let catalog_path = state.cli.catalog_path.as_ref().unwrap();

        for data in &state.apex_data {
            if data.service_bundles.is_empty() {
                continue;
            }

            let apex_dir = if data.short_name.is_empty() {
                output_path.join(APEX_DIR)
            } else {
                output_path.join(APEX_DIR).join(&data.short_name)
            };

            for sb in &data.service_bundles {
                for (key, resource) in &sb.resources {
                    self.copy_override(
                        catalog_path,
                        resource,
                        &data.short_name,
                        key,
                        &output_path,
                        &apex_dir,
                    )?;
                }
            }
        }

        Ok(())
    }
}

impl CopyApexOverrides {
    fn copy_override(
        &self,
        catalog_path: &Path,
        resource: &crate::rust::steps::apex_data::ResourceData,
        short_name: &str,
        key: &str,
        output_path: &Path,
        apex_dir: &Path,
    ) -> Result<()> {
        if let Some(s) = &resource.src {
            let src_path = catalog_path.join(s);
            let filename = &resource.filename;

            let target_dir = match key {
                "orchestration" => {
                    output_path.join(CONFIGS_DIR).join("orchestration").join(short_name)
                }
                "authz" => {
                    let perm_dir =
                        output_path.join(CONFIGS_DIR).join("permissions").join(short_name);
                    if perm_dir.exists() {
                        perm_dir
                    } else {
                        output_path.join(CONFIGS_DIR).join("acls").join(short_name)
                    }
                }
                "health" => output_path.join(CONFIGS_DIR).join("health").join(short_name),
                _ => apex_dir.to_path_buf(),
            };

            fs::create_dir_all(&target_dir)?;
            let dst_path = target_dir.join(filename);
            if src_path.exists() {
                fs::copy(&src_path, &dst_path)?;
            } else {
                anyhow::bail!(
                    "Source file '{}' for override '{}' not found",
                    src_path.display(),
                    key
                );
            }
        }
        Ok(())
    }
}
