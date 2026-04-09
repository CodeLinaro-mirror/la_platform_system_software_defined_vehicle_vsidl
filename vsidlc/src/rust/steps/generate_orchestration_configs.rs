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
use crate::rust::steps::apex_data::ApexData;
use crate::util::write_bytes_to_file;
use anyhow::Result;
use heck::ToSnakeCase;
use protobuf::Enum;
use sdv_vpm_api::power::PowerStateReport;
use sdv_vpm_api::vehicle::VpmVehicleState;
use serde_json::json;
use std::collections::HashSet;
use std::fs;

pub struct GenerateOrchestrationConfigs;

impl GeneratorStepExecution for GenerateOrchestrationConfigs {
    fn should_run(&self, state: &GeneratorToolState) -> bool {
        !state.apex_data.is_empty()
    }

    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        let output_path = state.cli.output_path.clone().unwrap_or_default();
        let configs_dir = output_path.join(CONFIGS_DIR).join("orchestration");

        for data in &state.apex_data {
            let orch_dir = if data.short_name.is_empty() {
                configs_dir.clone()
            } else {
                configs_dir.join(&data.short_name)
            };

            if data.vms.is_empty() {
                self.generate_default_orchestration(&orch_dir, state, data)?;
            } else {
                self.generate_custom_orchestration(&orch_dir, state, data)?;
            }
        }

        Ok(())
    }
}

impl GenerateOrchestrationConfigs {
    fn generate_default_orchestration(
        &self,
        orch_dir: &std::path::Path,
        state: &GeneratorToolState,
        data: &ApexData,
    ) -> Result<()> {
        if data.service_bundles.is_empty() {
            return Ok(());
        }
        fs::create_dir_all(orch_dir)?;

        let vm_name =
            data.package_name.rsplit_once('.').map(|(_, s)| s).unwrap_or(&data.package_name);

        let mut bp_data = json!(data);
        bp_data.as_object_mut().unwrap().insert("vm_name".to_string(), json!(vm_name));
        bp_data
            .as_object_mut()
            .unwrap()
            .insert("generate_vm_configs".to_string(), json!(data.generate_vm_configs));

        let bp_content =
            state.handlebars.as_ref().unwrap().render("orchestration_android_bp", &bp_data)?;
        write_bytes_to_file(
            &bp_content,
            &orch_dir.join("Android.bp"),
            state.cli.android_bp_formatter,
            state.cli.textproto_formatter,
        )?;

        for sb in &data.service_bundles {
            let orch_res = sb.resources.get("orchestration").unwrap();
            if orch_res.src.is_some() {
                continue;
            }

            let mut template_data = json!(data);
            let map = template_data.as_object_mut().unwrap();
            map.insert("service_bundle_name".to_string(), json!(sb.name));
            map.insert("vm_name".to_string(), json!(vm_name));

            let content = state
                .handlebars
                .as_ref()
                .unwrap()
                .render("service_bundle_orchestration_config", &template_data)?;
            write_bytes_to_file(
                &content,
                &orch_dir.join(&orch_res.filename),
                state.cli.android_bp_formatter,
                state.cli.textproto_formatter,
            )?;
        }

        if data.generate_vm_configs {
            let vm_config_file_name = format!("vm_{}_orch_config.textproto", vm_name);
            let mut vm_template_data = json!(data);
            let map = vm_template_data.as_object_mut().unwrap();
            map.insert("vm_name".to_string(), json!(vm_name));
            map.insert("groups".to_string(), json!([]));
            map.insert("states".to_string(), json!([]));

            let vm_config_content = state
                .handlebars
                .as_ref()
                .unwrap()
                .render("vm_orchestration_config", &vm_template_data)?;
            write_bytes_to_file(
                &vm_config_content,
                &orch_dir.join(vm_config_file_name),
                state.cli.android_bp_formatter,
                state.cli.textproto_formatter,
            )?;
        }

        Ok(())
    }

    fn generate_custom_orchestration(
        &self,
        orch_dir: &std::path::Path,
        state: &GeneratorToolState,
        data: &ApexData,
    ) -> Result<()> {
        let service_bundle_names: HashSet<&str> =
            data.service_bundles.iter().map(|s| s.name.as_str()).collect();
        fs::create_dir_all(orch_dir)?;

        let mut bp_vms = Vec::new();
        for vm in &data.vms {
            let mut filtered_instances = Vec::new();
            for instance in &vm.instances {
                // If service_bundle_names is empty, it means we generate a global orchestration
                // config. In this mode, we only want to generate the VM orchestration
                // configuration (.textproto) and its corresponding prebuilt_etc
                // in Android.bp, but NOT the individual service bundle orchestration configs,
                // as those are generated in their respective APEX folders.
                if !service_bundle_names.is_empty()
                    && service_bundle_names.contains(instance.service_bundle.as_str())
                {
                    filtered_instances.push(instance.clone());
                }
            }
            // Always include the VM to ensure global prebuilt_etc (like textprotos) are generated.
            let mut vm_copy = vm.clone();
            vm_copy.instances = filtered_instances;
            bp_vms.push(vm_copy);
        }

        let mut bp_data = json!(data);
        bp_data["vms"] = json!(bp_vms);
        bp_data["generate_vm_configs"] = json!(data.generate_vm_configs);

        if !bp_vms.is_empty() {
            bp_data["vm_name"] = json!(bp_vms[0].name.to_snake_case());
        }

        let bp_content =
            state.handlebars.as_ref().unwrap().render("orchestration_android_bp", &bp_data)?;
        write_bytes_to_file(
            &bp_content,
            &orch_dir.join("Android.bp"),
            state.cli.android_bp_formatter,
            state.cli.textproto_formatter,
        )?;

        for vm in &data.vms {
            if data.generate_vm_configs {
                let vm_config_file_name =
                    format!("vm_{}_orch_config.textproto", vm.name.to_snake_case());
                let vm_template_data = json!({
                    "year": data.year,
                    "vm_name": vm.name,
                    "groups": vm.groups,
                    "states": vm.states,
                    "instances": vm.instances,
                    "package_name": data.package_name,
                });

                let vm_config_content = state
                    .handlebars
                    .as_ref()
                    .unwrap()
                    .render("vm_orchestration_config", &vm_template_data)?;
                write_bytes_to_file(
                    &vm_config_content,
                    &orch_dir.join(vm_config_file_name),
                    state.cli.android_bp_formatter,
                    state.cli.textproto_formatter,
                )?;
            }

            for instance in &vm.instances {
                let sb = data.service_bundles.iter().find(|s| s.name == instance.service_bundle);
                if let Some(sb) = sb {
                    let orch_res = sb.resources.get("orchestration").unwrap();
                    if orch_res.src.is_some() {
                        continue;
                    }

                    let template_data = json!({
                        "year": data.year,
                        "instance": instance,
                        "vm_name": vm.name,
                        "package_name": data.package_name,
                    });

                    let content = state
                        .handlebars
                        .as_ref()
                        .unwrap()
                        .render("service_bundle_orchestration_config", &template_data)?;
                    write_bytes_to_file(
                        &content,
                        &orch_dir.join(&orch_res.filename),
                        state.cli.android_bp_formatter,
                        state.cli.textproto_formatter,
                    )?;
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

    // Handle OR (lowest precedence)
    if let Some((left, right)) = split_by_op(input, "||") {
        let mut result = format!("{:indent$}or {{\n", "", indent = indent);
        result.push_str(&parse_condition_in_expression(left, indent + 4));
        result.push_str(&parse_condition_in_expression(right, indent + 4));
        result.push_str(&format!("{:indent$}}}\n", "", indent = indent));
        return result;
    }

    // Handle AND
    if let Some((left, right)) = split_by_op(input, "&&") {
        let mut result = format!("{:indent$}and {{\n", "", indent = indent);
        result.push_str(&parse_condition_in_expression(left, indent + 4));
        result.push_str(&parse_condition_in_expression(right, indent + 4));
        result.push_str(&format!("{:indent$}}}\n", "", indent = indent));
        return result;
    }

    // Handle NOT
    if let Some(inner) = input.strip_prefix('!') {
        let mut result = format!("{:indent$}not {{\n", "", indent = indent);
        result.push_str(&parse_condition(inner.trim(), indent + 4));
        result.push_str(&format!("{:indent$}}}\n", "", indent = indent));
        return result;
    }

    // Handle Parentheses
    if input.starts_with('(') && input.ends_with(')') {
        return parse_condition(&input[1..input.len() - 1], indent);
    }

    // Leaf condition
    render_leaf_condition(input, indent)
}

fn parse_condition_in_expression(input: &str, indent: usize) -> String {
    let input = input.trim();
    if input.is_empty() {
        return "".to_string();
    }

    // Recursively parse complex sub-conditions or render leaf conditions.
    if input.contains("&&")
        || input.contains("||")
        || input.starts_with('!')
        || input.starts_with('(')
    {
        return parse_condition(input, indent);
    }

    render_leaf_condition(input, indent)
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

fn split_by_op<'a>(input: &'a str, op: &str) -> Option<(&'a str, &'a str)> {
    let mut depth = 0;
    let bytes = input.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b'(' {
            depth += 1;
        } else if bytes[i] == b')' {
            depth -= 1;
        } else if depth == 0 && input[i..].starts_with(op) {
            return Some((&input[..i], &input[i + op.len()..]));
        }
    }
    None
}
