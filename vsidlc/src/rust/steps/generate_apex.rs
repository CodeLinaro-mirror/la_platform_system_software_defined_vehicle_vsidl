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
//! Generates apex files for a VSIDL project.

use crate::cli::{AndroidBpFormat, TextprotoFormat};
use crate::rust::generator::CONFIGS_DIR;
use crate::rust::generator_step::GeneratorStepExecution;
use crate::rust::generator_tool_state::GeneratorToolState;
use crate::util::write_bytes_to_file;
use anyhow::Result;
use handlebars::Handlebars;
use heck::ToSnakeCase;
use serde_json::json;
use std::fs;
use std::path::Path;
use vsidl_v1_parser::service_bundle_symbol::ServiceBundleSource;

pub struct GenerateApex;

impl GeneratorStepExecution for GenerateApex {
    fn should_run(&self, state: &GeneratorToolState) -> bool {
        state.cli.apex // Only run if --apex flag is provided
    }

    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        let output_path = &state.cli.output_path.clone().unwrap_or_default();
        let symbol_table = &state.symbol_table;
        let handlebars = state.handlebars.as_ref().unwrap();

        let service_bundles_symbols: Vec<_> = symbol_table
            .get_all_service_bundle_symbols()
            .into_iter()
            .filter(|service_bundle| service_bundle.source == ServiceBundleSource::CATALOG)
            .collect();
        if service_bundles_symbols.is_empty() {
            anyhow::bail!("No service bundles found in the catalog.");
        }

        let package_name =
            service_bundles_symbols[0].symbol.enclosing_scope(symbol_table).full_name(symbol_table);

        let service_bundle_names: Vec<String> =
            service_bundles_symbols.iter().map(|s| s.name().to_string()).collect();

        let service_bundles_data: Vec<_> = service_bundles_symbols
            .iter()
            .map(|s| {
                let name = s.name();
                let full_name = s.full_name(symbol_table);
                let short_name =
                    name.strip_prefix("ServiceBundle").unwrap_or(&name).to_snake_case();
                json!({
                    "name": name,
                    "full_name": full_name,
                    "short_name": short_name,
                    "snake_case_name": name.to_snake_case(),
                })
            })
            .collect();

        let base_package_name =
            package_name.rsplit_once('.').map(|(p, _)| p).unwrap_or(&package_name);

        let data = json!({
            "year": crate::rust::generator::get_current_year(),
            "package_name": package_name,
            "base_package_name": base_package_name,
            "service_bundle_names": service_bundle_names,
            "service_bundles": service_bundles_data,
        });

        generate_orchestration_files(
            output_path,
            handlebars,
            &data,
            state.cli.android_bp_formatter,
            state.cli.textproto_formatter,
        )?;
        Ok(())
    }
}

fn generate_orchestration_files(
    output_path: &Path,
    handlebars: &Handlebars,
    data: &serde_json::Value,
    android_bp_format: AndroidBpFormat,
    textproto_format: TextprotoFormat,
) -> anyhow::Result<()> {
    let config_dir = output_path.join(CONFIGS_DIR).join("orchestration");
    fs::create_dir_all(&config_dir)?;

    let package_name = data["package_name"].as_str().unwrap();
    let vm_name = package_name.rsplit_once('.').map(|(_, s)| s).unwrap_or(package_name);
    let mut bp_data = data.clone();
    bp_data.as_object_mut().unwrap().insert("vm_name".to_string(), json!(vm_name));

    let bp_content = handlebars.render("orchestration_android_bp", &bp_data)?;
    write_bytes_to_file(
        &bp_content,
        &config_dir.join("Android.bp"),
        android_bp_format,
        textproto_format,
    )?;

    let service_bundles = data["service_bundles"].as_array().unwrap();

    for service_bundle_data in service_bundles {
        let service_bundle_name = service_bundle_data["name"].as_str().unwrap();
        let short_name = service_bundle_data["short_name"].as_str().unwrap();
        let file_name = format!("{}_config.textproto", short_name);

        let mut template_data = data.clone();
        let map = template_data.as_object_mut().unwrap();
        map.insert("service_bundle_name".to_string(), json!(service_bundle_name));
        map.insert("vm_name".to_string(), json!(vm_name));

        let content = handlebars.render("service_bundle_orchestration_config", &template_data)?;
        write_bytes_to_file(
            &content,
            &config_dir.join(file_name),
            android_bp_format,
            textproto_format,
        )?;
    }

    let vm_config_file_name = format!("vm_{}_orch_config.textproto", vm_name);
    let mut vm_template_data = data.clone();
    vm_template_data.as_object_mut().unwrap().insert("vm_name".to_string(), json!(vm_name));

    let vm_config_content = handlebars.render("vm_orchestration_config", &vm_template_data)?;
    write_bytes_to_file(
        &vm_config_content,
        &config_dir.join(vm_config_file_name),
        android_bp_format,
        textproto_format,
    )?;

    Ok(())
}
