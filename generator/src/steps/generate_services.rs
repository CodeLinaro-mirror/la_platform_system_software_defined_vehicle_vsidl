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
//! Generates services Rust code for service bundles.

use crate::android_bp;
use crate::generator::SERVICES_DIR;
use crate::generator_step::GeneratorStepExecution;
use crate::generator_tool_state::GeneratorToolState;
use crate::service_bundle::{ServiceBundleContext, extract_proto_typename_from_unit_type};
use crate::util::write_bytes_to_file;
use anyhow::{Ok, Result};
use serde_derive::Serialize;
use std::collections::BTreeSet;
use std::fs;
use vsidl_v1_parser::service_bundle_symbol::ServiceBundleSource;

#[derive(Serialize)]
struct ServicesTemplateData {
    context: ServiceBundleContext,
    crate_name: String,
    package_name: String,
    dependencies: Vec<String>,
    proto_imports: Vec<String>,
    genrule: bool,
    catalog_module_name: String,
    generate_defaults: bool,
    module_suffix: String,
    modification_warning: bool,
    rel_main_rs_path: String,
}

pub struct GenerateServices;

impl GeneratorStepExecution for GenerateServices {
    fn should_run(&self, state: &GeneratorToolState) -> bool {
        state.cli.services
    }

    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        let output_path = state.cli.output_path.clone().unwrap_or_default();
        let hwc_path = state.cli.hwc.clone().unwrap_or_else(|| {
            output_path
                .parent()
                .unwrap_or_else(|| std::path::Path::new(""))
                .join(crate::generator::HWC_DIR)
        });
        let hwc_exists = hwc_path.exists();
        if !hwc_exists {
            fs::create_dir_all(&hwc_path)?;
        }

        let symbol_table = &state.symbol_table;
        let format = &state.cli.rust_formatter;
        let cli = &state.cli;
        let handlebars = state.handlebars.as_ref().unwrap();

        // Setup rustfmt before generating anything that would stay unformatted if environment variables are incorrect
        let mut rust_formatter = formatter::get_rust_formatter(*format);

        for service_bundle in symbol_table
            .get_all_service_bundle_symbols()
            .iter()
            .filter(|s| s.source == ServiceBundleSource::CATALOG)
        {
            let context = ServiceBundleContext::from(service_bundle, symbol_table, cli);
            let mut proto_imports_set = BTreeSet::new();
            for rpc_server in &context.rpc_servers {
                for method in &rpc_server.unit_type.methods {
                    proto_imports_set.insert(format!(
                        "use {}::{}::{};",
                        method.request.crate_name,
                        method.request.file_name,
                        method.request.message_name
                    ));
                    proto_imports_set.insert(format!(
                        "use {}::{}::{};",
                        method.response.crate_name,
                        method.response.file_name,
                        method.response.message_name
                    ));
                }
            }
            for rpc_client in &context.rpc_clients {
                for method in &rpc_client.unit_type.methods {
                    proto_imports_set.insert(format!(
                        "use {}::{}::{};",
                        method.request.crate_name,
                        method.request.file_name,
                        method.request.message_name
                    ));
                    proto_imports_set.insert(format!(
                        "use {}::{}::{};",
                        method.response.crate_name,
                        method.response.file_name,
                        method.response.message_name
                    ));
                }
            }
            for publication in &context.publications {
                let unit_type = &publication.0.unit_type;
                proto_imports_set.insert(format!(
                    "use {}::{}::{};",
                    unit_type.crate_name,
                    unit_type.proto_filename,
                    extract_proto_typename_from_unit_type(&unit_type.proto_type_name)
                ));
            }
            for subscription in &context.subscriptions {
                let unit_type = &subscription.0.unit_type;
                proto_imports_set.insert(format!(
                    "use {}::{}::{};",
                    unit_type.crate_name,
                    unit_type.proto_filename,
                    extract_proto_typename_from_unit_type(&unit_type.proto_type_name)
                ));
            }

            let rel_service_dir = context
                .full_name
                .split('.')
                .fold(std::path::PathBuf::from(SERVICES_DIR), |acc, part| acc.join(part));
            let rel_main_rs_path = rel_service_dir.join("src/main.rs");

            let mut data = ServicesTemplateData {
                context,
                crate_name: android_bp::Context::get_crate_and_library_name_from_service_bundle(
                    (*service_bundle).clone(),
                    symbol_table,
                ),
                package_name: service_bundle
                    .symbol
                    .enclosing_scope(symbol_table)
                    .full_name(symbol_table),
                dependencies: android_bp::Context::collect_dependencies(
                    (*service_bundle).clone(),
                    symbol_table,
                ),
                proto_imports: proto_imports_set.into_iter().collect(),
                genrule: state.cli.genrule(),
                catalog_module_name: state.main_genrule_name.clone().unwrap_or_default(),
                generate_defaults: true,
                module_suffix: "_gen".to_string(),
                modification_warning: true,
                rel_main_rs_path: rel_main_rs_path.to_string_lossy().into_owned(),
            };

            let service_dir = output_path.join(&rel_service_dir);
            fs::create_dir_all(service_dir.join("src"))?;

            let bp_content = handlebars.render("services_android_bp", &data)?;
            write_bytes_to_file(
                &bp_content,
                &service_dir.join("Android.bp"),
                state.cli.android_bp_formatter,
                state.cli.textproto_formatter,
            )?;

            let main_rs_content = handlebars.render("services_main_rs", &data)?;
            let formatted_content = rust_formatter.format(&main_rs_content)?;

            if !state.cli.genrule() {
                let main_rs_path = output_path.join(&rel_main_rs_path);
                write_bytes_to_file(
                    &formatted_content,
                    &main_rs_path,
                    state.cli.android_bp_formatter,
                    state.cli.textproto_formatter,
                )?;
            }

            if !hwc_exists {
                data.module_suffix = "".to_string();
                data.generate_defaults = false;
                // Handwritten code never uses genrules because it needs to be modifiable
                data.genrule = false;
                data.modification_warning = false;

                let hwc_service_dir = hwc_path.join(&rel_service_dir);
                fs::create_dir_all(hwc_service_dir.join("src"))?;

                let hwc_bp_content = handlebars.render("services_android_bp", &data)?;
                write_bytes_to_file(
                    &hwc_bp_content,
                    &hwc_service_dir.join("Android.bp"),
                    state.cli.android_bp_formatter,
                    state.cli.textproto_formatter,
                )?;

                let hwc_main_rs_content = handlebars.render("services_main_rs", &data)?;
                let formatted_content = rust_formatter.format(&hwc_main_rs_content)?;
                let hwc_main_rs_path = hwc_path.join(&rel_main_rs_path);
                write_bytes_to_file(
                    &formatted_content,
                    &hwc_main_rs_path,
                    state.cli.android_bp_formatter,
                    state.cli.textproto_formatter,
                )?;
            }
        }

        Ok(())
    }
}
