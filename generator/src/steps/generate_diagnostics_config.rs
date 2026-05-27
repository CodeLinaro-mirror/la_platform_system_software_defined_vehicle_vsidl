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
use vsidl_v1::diagnostics_syntax::DiagnosticsDeclaration;
use vsidl_v1_parser::DiagnosticsInfo;
use vsidl_v1_parser::specific_symbols::service_bundle_symbol::ServiceBundleSymbol;

pub struct GenerateDiagnosticsConfig;

impl GeneratorStepExecution for GenerateDiagnosticsConfig {
    fn should_run(&self, state: &GeneratorToolState) -> bool {
        !state.cli.genrule() // Only run when generating genrules/configs
    }

    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        let symbol_table = &state.symbol_table;
        let bundles = symbol_table.get_all_service_bundle_symbols();

        for apex_data in &state.apex_data {
            for sb_data in &apex_data.service_bundles {
                if let Some(res) = sb_data.resources.get("diagnostics") {
                    let service_bundle_symbol = bundles
                        .iter()
                        .find(|b| b.full_name(symbol_table) == sb_data.full_name)
                        .cloned();

                    if let Some(symbol) = service_bundle_symbol {
                        if symbol.diagnostics_info.is_none() {
                            continue;
                        }

                        let diagnostics_declaration =
                            self.generate_diagnostics_declaration_config(symbol);
                        let bytes = diagnostics_declaration.write_to_bytes()?;

                        let sb_dir = if apex_data.short_name.is_empty() {
                            state
                                .cli
                                .output_path
                                .clone()
                                .unwrap_or_default()
                                .join(APEX_DIR)
                                .join(&sb_data.name)
                        } else {
                            state
                                .cli
                                .output_path
                                .clone()
                                .unwrap_or_default()
                                .join(APEX_DIR)
                                .join(&apex_data.short_name)
                                .join(&sb_data.name)
                        };

                        let path = sb_dir.join(&res.filename);
                        std::fs::create_dir_all(path.parent().unwrap())?;
                        self.write_if_changed(&bytes, &path)?;
                    }
                }
            }
        }

        Ok(())
    }
}

impl GenerateDiagnosticsConfig {
    fn write_if_changed(&self, bytes: &[u8], path: &Path) -> Result<()> {
        if let Ok(existing) = std::fs::read(path) {
            if existing == bytes {
                return Ok(());
            }
        }
        std::fs::write(path, bytes)?;
        Ok(())
    }

    fn generate_diagnostics_declaration_config(
        &self,
        service_bundle_symbol: &ServiceBundleSymbol,
    ) -> DiagnosticsDeclaration {
        service_bundle_symbol
            .diagnostics_info
            .as_ref()
            .map(DiagnosticsInfo::as_raw)
            .unwrap_or_default()
            .clone()
    }
}
