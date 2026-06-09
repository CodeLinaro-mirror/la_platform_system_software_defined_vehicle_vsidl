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

use crate::generator_step::GeneratorStepExecution;
use crate::generator_tool_state::GeneratorToolState;
use crate::steps::apex_data::ApexData;
use anyhow::Result;
use heck::ToSnakeCase;
use serde_derive::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub struct GenerateReadme;

#[derive(Serialize)]
struct ReadmeTemplateData {
    apexes: Vec<ReadmeApexData>,
    main_package: String,
    cli: ReadmeCli,
    year: i32,
    product_packages_line: String,
    manual_execution_line: String,
    orchestration_line: String,
    logcat_line: String,
}

#[derive(Serialize)]
struct ReadmeApexData {
    package_name: String,
    service_bundles: Vec<ReadmeBundleData>,
}

#[derive(Serialize)]
struct ReadmeBundleData {
    name: String,
    version_name: String,
}

#[derive(Serialize)]
struct ReadmeCli {
    catalog_path: String,
    output_path: String,
    services: bool,
    apex: bool,
    target_api: String,
}

impl GeneratorStepExecution for GenerateReadme {
    fn should_run(&self, state: &GeneratorToolState) -> bool {
        state.cli.apex && state.cli.target_api.to_lowercase() == "latest"
    }

    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        // Filter out artificial packages (like 'sdv' with no bundles)
        let filtered_apexes: Vec<&ApexData> =
            state.apex_data.iter().filter(|a| !a.service_bundles.is_empty()).collect();

        if filtered_apexes.is_empty() {
            return Ok(());
        }

        let main_package = filtered_apexes[0].package_name.clone();
        let year = filtered_apexes[0].year;

        // Robust path simplification for the vsidlc command
        let (catalog_display, output_display) = self.get_display_paths(
            state.cli.catalog_path.as_ref().unwrap(),
            state.cli.output_path.as_ref().unwrap(),
        );

        let readme_cli = ReadmeCli {
            catalog_path: catalog_display,
            output_path: output_display,
            services: state.cli.services,
            apex: state.cli.apex,
            target_api: state.cli.target_api.clone(),
        };

        let mut product_packages = BTreeSet::new();
        let mut manual_execution_commands = BTreeSet::new();
        let mut orchestration_commands = BTreeSet::new();
        let mut logcat_tags = BTreeSet::new();
        let mut readme_apexes = Vec::new();

        for apex in &filtered_apexes {
            readme_apexes.push(ReadmeApexData {
                package_name: apex.package_name.clone(),
                service_bundles: apex
                    .service_bundles
                    .iter()
                    .map(|sb| ReadmeBundleData {
                        name: sb.name.clone(),
                        version_name: sb.version_name.clone(),
                    })
                    .collect(),
            });

            product_packages.insert(apex.package_name.clone());

            if apex.vms.is_empty() {
                product_packages.insert(format!(
                    "vm_{}_orchestration_configurations",
                    apex.default_vm_name.to_snake_case()
                ));
                product_packages
                    .insert(format!("vm_{}_vsidl_config", apex.default_vm_name.to_snake_case()));
                orchestration_commands.insert(format!(
                    "adb shell setprop persist.sdv.orchestrator_config_path \"etc/orch/vm_{}_orch_config.textproto\"",
                    apex.default_vm_name.to_snake_case()
                ));
                for sb in &apex.service_bundles {
                    manual_execution_commands.insert(format!(
                        "adb shell sdv_service_bundle start local-vm:{}.{}/instance",
                        apex.package_name, sb.name
                    ));
                    logcat_tags.insert(format!(
                        "{}_{}_instance:*",
                        apex.package_name.replace('.', "_"),
                        sb.name
                    ));
                }
            } else {
                for vm in &apex.vms {
                    product_packages.insert(format!(
                        "vm_{}_orchestration_configurations",
                        vm.name.to_snake_case()
                    ));
                    product_packages.insert(format!("vm_{}_vsidl_config", vm.name.to_snake_case()));
                    orchestration_commands.insert(format!(
                        "adb shell setprop persist.sdv.orchestrator_config_path \"etc/orch/vm_{}_orch_config.textproto\"",
                        vm.name.to_snake_case()
                    ));
                    for instance_symbol in
                        state.symbol_table.get_all_service_bundle_instance_symbols()
                    {
                        if instance_symbol.owning_vm(&state.symbol_table).name() == vm.name {
                            if let Some(manifest) = instance_symbol.manifest(&state.symbol_table) {
                                let owning_apex = manifest.owning_apex(&state.symbol_table);
                                let owning_apex_name = owning_apex.full_name(&state.symbol_table);
                                if let Some(bundle) =
                                    instance_symbol.service_bundle(&state.symbol_table)
                                {
                                    let bundle_name = bundle.name();
                                    let instance_name = instance_symbol.name();

                                    manual_execution_commands.insert(format!(
                                        "adb shell sdv_service_bundle start local-vm:{}.{}/{}",
                                        owning_apex_name, bundle_name, instance_name
                                    ));

                                    let logcat_tag = if let Some(tag) = &manifest.log_tag {
                                        format!("{}:*", tag)
                                    } else {
                                        format!(
                                            "{}_{}_instance:*",
                                            owning_apex_name.replace('.', "_"),
                                            bundle_name
                                        )
                                    };
                                    logcat_tags.insert(logcat_tag);
                                }
                            }
                        }
                    }
                }
            }
        }

        let template_data = ReadmeTemplateData {
            apexes: readme_apexes,
            main_package,
            cli: readme_cli,
            year,
            product_packages_line: product_packages
                .into_iter()
                .collect::<Vec<_>>()
                .join(" \\\n    "),
            manual_execution_line: manual_execution_commands
                .into_iter()
                .collect::<Vec<_>>()
                .join("\n"),
            orchestration_line: orchestration_commands.into_iter().collect::<Vec<_>>().join("\n"),
            logcat_line: format!(
                "adb logcat *:F {}",
                logcat_tags.into_iter().collect::<Vec<_>>().join(" ")
            ),
        };

        let handlebars = state.handlebars.as_ref().expect("Handlebars not initialized");
        let rendered = handlebars.render("readme", &template_data)?;

        let final_output_path = state.cli.output_path.clone().unwrap_or_default();
        let readme_file = final_output_path.join("README.md");
        fs::write(readme_file, rendered)?;

        Ok(())
    }
}

impl GenerateReadme {
    fn get_display_paths(&self, catalog: &Path, output: &Path) -> (String, String) {
        let cat_abs = catalog.canonicalize().unwrap_or_else(|_| catalog.to_path_buf());
        let out_abs = output.canonicalize().unwrap_or_else(|_| output.to_path_buf());

        // Find the lowest common ancestor
        let cat_comps: Vec<_> = cat_abs.components().collect();
        let out_comps: Vec<_> = out_abs.components().collect();

        let mut common_len = 0;
        for (c1, c2) in cat_comps.iter().zip(out_comps.iter()) {
            if c1 == c2 {
                common_len += 1;
            } else {
                break;
            }
        }

        // We want a meaningful common parent (more than just root '/')
        if common_len > 1 {
            let mut common_parent = PathBuf::new();
            for comp in cat_comps.iter().take(common_len) {
                common_parent.push(comp);
            }

            let cat_rel = cat_abs.strip_prefix(&common_parent).unwrap();
            let out_rel = out_abs.strip_prefix(&common_parent).unwrap();

            let cat_display = if cat_rel.as_os_str().is_empty() {
                ".".to_string()
            } else {
                cat_rel.to_string_lossy().to_string()
            };

            let out_display = if out_rel.as_os_str().is_empty() {
                ".".to_string()
            } else {
                out_rel.to_string_lossy().to_string()
            };

            return (cat_display, out_display);
        }

        // If no common parent other than /, check current directory
        if let Ok(cwd) = std::env::current_dir() {
            if let (Ok(cat_rel), Ok(out_rel)) =
                (cat_abs.strip_prefix(&cwd), out_abs.strip_prefix(&cwd))
            {
                let cat_display = if cat_rel.as_os_str().is_empty() {
                    ".".to_string()
                } else {
                    cat_rel.to_string_lossy().to_string()
                };

                let out_display = if out_rel.as_os_str().is_empty() {
                    ".".to_string()
                } else {
                    out_rel.to_string_lossy().to_string()
                };

                return (cat_display, out_display);
            }
        }

        // Fallback: keep as provided by user if unrelated
        (catalog.to_string_lossy().to_string(), output.to_string_lossy().to_string())
    }
}
