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

use crate::generator::GENERATED_RS_SOURCES_DIR;
use crate::generator_step::GeneratorStepExecution;
use crate::generator_tool_state::GeneratorToolState;
use anyhow::Result;
use std::fs;

pub struct SetupOutputDirectory;

impl GeneratorStepExecution for SetupOutputDirectory {
    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        let output_path = state.cli.output_path.clone().unwrap_or_default();
        let root_dir = output_path.join(GENERATED_RS_SOURCES_DIR);
        fs::create_dir_all(&root_dir)?;

        if !state.apex_data.is_empty() {
            let apex_dir = output_path.join(crate::generator::APEX_DIR);
            fs::create_dir_all(&apex_dir)?;

            let vm_dir = output_path.join(crate::generator::VM_DIR);
            fs::create_dir_all(&vm_dir)?;
        }

        if state.cli.services {
            let services_dir = output_path.join(crate::generator::SERVICES_DIR);
            fs::create_dir_all(&services_dir)?;
        }

        Ok(())
    }
}
