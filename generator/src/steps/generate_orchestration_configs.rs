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

use crate::generator::{APEX_DIR, VM_DIR};
use crate::generator_step::GeneratorStepExecution;
use crate::generator_tool_state::GeneratorToolState;
use crate::steps::apex_data::ApexData;
use crate::util::write_bytes_to_file;
use anyhow::Result;
use heck::ToSnakeCase;
use protobuf::Enum;
use protobuf::text_format::parse_from_str;
use sdv_orch_dist_config_proto::service_bundle_config::ServiceBundleConfig;
use sdv_orch_dist_config_proto::vm_config::VmConfig;
use sdv_vpm_api::power::PowerStateReport;
use sdv_vpm_api::vehicle::VpmVehicleState;
use serde_json::json;
use std::fs;
use vsidl_v1_parser::condition_parser::{self, ConditionExpr};

pub struct GenerateOrchestrationConfigs;

impl GeneratorStepExecution for GenerateOrchestrationConfigs {
    fn should_run(&self, state: &GeneratorToolState) -> bool {
        !state.apex_data.is_empty() || !state.vms_data.is_empty()
    }

    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        let output_path = state.cli.output_path.clone().unwrap_or_default();

        if state.vms_data.is_empty() {
            if let Some(data) = state.apex_data.first() {
                self.generate_default_orchestration(&output_path, state, data)?;
            }
        } else {
            self.generate_custom_orchestration_vms(&output_path, state)?;
        }

        Ok(())
    }
}

impl GenerateOrchestrationConfigs {
    fn generate_default_orchestration(
        &self,
        output_path: &std::path::Path,
        state: &GeneratorToolState,
        apex: &ApexData,
    ) -> Result<()> {
        if apex.service_bundles.is_empty() {
            return Ok(());
        }

        let vm_name = &apex.default_vm_name;

        for sb in &apex.service_bundles {
            let orch_res = sb.resources.get("orchestration").unwrap();
            if orch_res.src.is_some() {
                continue;
            }

            let sb_dir = output_path.join(APEX_DIR).join(&apex.name).join(&sb.name);
            fs::create_dir_all(&sb_dir)?;

            let mut template_data = json!(apex);
            let map = template_data.as_object_mut().unwrap();
            map.insert("service_bundle_name".to_string(), json!(sb.name));
            map.insert("vm_name".to_string(), json!(vm_name));
            map.insert("package_name".to_string(), json!(apex.name));

            let content = state
                .handlebars
                .as_ref()
                .unwrap()
                .render("service_bundle_orchestration_config", &template_data)?;

            let file_path = sb_dir.join(&orch_res.filename);

            if let Err(e) = parse_from_str::<ServiceBundleConfig>(&content) {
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

        // Generate VM configs
        let vm_dir = output_path.join(VM_DIR).join(vm_name.to_snake_case());
        fs::create_dir_all(&vm_dir)?;

        let vm_config_file_name = format!("vm_{}_orch_config.textproto", vm_name.to_snake_case());
        let mut vm_template_data = json!(apex);
        let map = vm_template_data.as_object_mut().unwrap();
        map.insert("vm_name".to_string(), json!(vm_name));
        map.insert("groups".to_string(), json!([]));
        map.insert("states".to_string(), json!([]));
        map.insert("genrule".to_string(), json!(state.cli.genrule()));
        map.insert(
            "catalog_module_name".to_string(),
            json!(state.main_genrule_name.clone().unwrap_or_default()),
        );

        let vm_config_content = state
            .handlebars
            .as_ref()
            .unwrap()
            .render("vm_orchestration_config", &vm_template_data)?;

        let file_path = vm_dir.join(vm_config_file_name);

        if let Err(e) = parse_from_str::<VmConfig>(&vm_config_content) {
            eprintln!("WARNING: Failed to parse generated {}: {}", file_path.display(), e);
        }

        if !state.cli.genrule() {
            write_bytes_to_file(
                &vm_config_content,
                &file_path,
                state.cli.android_bp_formatter,
                state.cli.textproto_formatter,
            )?;
        }

        let vm_bp_content = state
            .handlebars
            .as_ref()
            .unwrap()
            .render("vm_configs_android_bp", &vm_template_data)?;
        write_bytes_to_file(
            &vm_bp_content,
            &vm_dir.join("Android.bp"),
            state.cli.android_bp_formatter,
            state.cli.textproto_formatter,
        )?;

        Ok(())
    }

    fn generate_custom_orchestration_vms(
        &self,
        output_path: &std::path::Path,
        state: &GeneratorToolState,
    ) -> Result<()> {
        let year = crate::generator::get_current_year();

        for vm in &state.vms_data {
            let vm_dir = output_path.join(VM_DIR).join(vm.name.to_snake_case());
            fs::create_dir_all(&vm_dir)?;

            let vm_config_file_name =
                format!("vm_{}_orch_config.textproto", vm.name.to_snake_case());
            let vm_template_data = json!({
                "year": year,
                "vm_name": vm.name,
                "groups": vm.groups,
                "states": vm.states,
                "instances": vm.instances,
                "genrule": state.cli.genrule(),
                "catalog_module_name": state.main_genrule_name.clone().unwrap_or_default(),
            });

            let vm_config_content = state
                .handlebars
                .as_ref()
                .unwrap()
                .render("vm_orchestration_config", &vm_template_data)?;

            let file_path = vm_dir.join(vm_config_file_name);

            if let Err(e) = parse_from_str::<VmConfig>(&vm_config_content) {
                eprintln!("WARNING: Failed to parse generated {}: {}", file_path.display(), e);
            }

            if !state.cli.genrule() {
                write_bytes_to_file(
                    &vm_config_content,
                    &file_path,
                    state.cli.android_bp_formatter,
                    state.cli.textproto_formatter,
                )?;
            }

            let vm_bp_content = state
                .handlebars
                .as_ref()
                .unwrap()
                .render("vm_configs_android_bp", &vm_template_data)?;
            write_bytes_to_file(
                &vm_bp_content,
                &vm_dir.join("Android.bp"),
                state.cli.android_bp_formatter,
                state.cli.textproto_formatter,
            )?;
        }

        // Generate service bundle-level orchestration configurations under real APEX directories
        for apex in &state.apex_data {
            for sb in &apex.service_bundles {
                let orch_res = sb.resources.get("orchestration").unwrap();
                if orch_res.src.is_some() {
                    continue;
                }

                for vm in &state.vms_data {
                    let instance = vm.instances.iter().find(|i| {
                        let sb_name = i
                            .service_bundle_full_name
                            .rsplit_once('.')
                            .map(|(_, s)| s)
                            .unwrap_or(&i.service_bundle);
                        *sb_name == sb.name
                    });

                    if let Some(instance) = instance {
                        let sb_dir = output_path.join(APEX_DIR).join(&apex.name).join(&sb.name);
                        fs::create_dir_all(&sb_dir)?;

                        let template_data = json!({
                            "year": year,
                            "instance": instance,
                            "vm_name": vm.name,
                            "package_name": apex.name,
                        });

                        let content = state
                            .handlebars
                            .as_ref()
                            .unwrap()
                            .render("service_bundle_orchestration_config", &template_data)?;

                        let file_path = sb_dir.join(&orch_res.filename);

                        if let Err(e) = parse_from_str::<ServiceBundleConfig>(&content) {
                            eprintln!(
                                "WARNING: Failed to parse generated {}: {}",
                                file_path.display(),
                                e
                            );
                        }

                        write_bytes_to_file(
                            &content,
                            &sb_dir.join(&orch_res.filename),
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

pub fn parse_condition(input: &str, indent: usize) -> String {
    let input = input.trim();
    if input.is_empty() {
        return "".to_string();
    }

    match condition_parser::parse(input) {
        Ok(expr) => render_condition(&expr, indent),
        Err(e) => {
            eprintln!("WARNING: failed to parse orchestration condition '{}': {}", input, e);
            render_leaf_condition(input, indent)
        }
    }
}

fn render_condition(expr: &ConditionExpr, indent: usize) -> String {
    match expr {
        ConditionExpr::And(left, right) => {
            let mut result = format!("{:indent$}and {{\n", "", indent = indent);
            result.push_str(&render_condition(left, indent + 4));
            result.push_str(&render_condition(right, indent + 4));
            result.push_str(&format!("{:indent$}}}\n", "", indent = indent));
            result
        }
        ConditionExpr::Or(left, right) => {
            let mut result = format!("{:indent$}or {{\n", "", indent = indent);
            result.push_str(&render_condition(left, indent + 4));
            result.push_str(&render_condition(right, indent + 4));
            result.push_str(&format!("{:indent$}}}\n", "", indent = indent));
            result
        }
        ConditionExpr::Not(inner) => {
            let mut result = format!("{:indent$}not {{\n", "", indent = indent);
            result.push_str(&render_condition(inner, indent + 4));
            result.push_str(&format!("{:indent$}}}\n", "", indent = indent));
            result
        }
        ConditionExpr::Leaf(leaf) => render_leaf_condition(leaf, indent),
    }
}

fn render_leaf_condition(input: &str, indent: usize) -> String {
    let input = input.trim();
    if is_power_state(input) {
        format!("{:indent$}power_state: \"{}\"\n", "", input, indent = indent)
    } else if is_vehicle_state(input) {
        format!("{:indent$}vehicle_state: \"{}\"\n", "", input, indent = indent)
    } else {
        format!(
            "{:indent$}custom_state {{ mode: \"{}\" state: \"ACTIVE\" }}\n",
            "",
            input,
            indent = indent
        )
    }
}

// Source: system/software_defined_vehicle/vpm/stable/vsidl/power.proto
fn is_power_state(s: &str) -> bool {
    PowerStateReport::from_str(s)
        .map(|v| v != PowerStateReport::REPORT_UNSPECIFIED)
        .unwrap_or(false)
}

// Source: system/software_defined_vehicle/vpm/stable/vsidl/vehicle.proto
fn is_vehicle_state(s: &str) -> bool {
    VpmVehicleState::from_str(s)
        .map(|v| v != VpmVehicleState::VEHICLE_STATE_UNSPECIFIED)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_invalid_orchestration_config_triggers_validation() {
        // Assert that malformed configurations will trigger the parser error.
        let invalid_content = "invalid_field_that_does_not_exist: 123";
        let result1 = parse_from_str::<ServiceBundleConfig>(invalid_content);
        assert!(result1.is_err(), "Validation should fail on malformed structures");

        let result2 = parse_from_str::<VmConfig>(invalid_content);
        assert!(result2.is_err(), "Validation should fail on malformed structures");
    }
}
