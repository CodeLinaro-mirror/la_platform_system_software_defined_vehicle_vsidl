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

use crate::generator_chain_builder::GeneratorChainBuilder;
use crate::generator_tool_state::GeneratorToolState;
use crate::steps::collect_apex_data::CollectApexData;
use crate::steps::copy_apex_overrides::CopyApexOverrides;
use crate::steps::generate_apex_metadata::GenerateApexMetadata;
use crate::steps::generate_authz_configs::GenerateAuthzConfigs;
use crate::steps::generate_diagnostics::GenerateDiagnostics;
use crate::steps::generate_diagnostics_config::GenerateDiagnosticsConfig;
use crate::steps::generate_health_configs::GenerateHealthConfigs;
use crate::steps::generate_main_android_bp::GenerateMainAndroidBp;
use crate::steps::generate_orchestration_configs::GenerateOrchestrationConfigs;
use crate::steps::generate_readme::GenerateReadme;
use crate::steps::generate_rpc::GenerateRpc;
use crate::steps::generate_service_bundle::GenerateServiceBundle;
use crate::steps::generate_services::GenerateServices;
use crate::steps::generate_someip_config::GenerateSomeipConfig;
use crate::steps::generate_vsidl_config::GenerateVsidlConfig;
use crate::steps::initialize_handlebars::InitializeHandlebars;
use crate::steps::setup_output_directory::SetupOutputDirectory;
use chrono::Datelike;
use heck::ToSnakeCase;
use vsidl_v1_parser::SymbolTable;
use vsidlc_cli::{AndroidBpFileGroups, Cli};

/// Directory name for generated Rust source files.
pub const GENERATED_RS_SOURCES_DIR: &str = "rust";
/// Directory name for generated service bundle code.
pub const SERVICE_BUNDLES_DIR: &str = "service_bundles";
/// Directory name for generated RPC code.
pub const RPC_DIR: &str = "rpc";
/// Directory name for generated APEX metadata.
pub const APEX_DIR: &str = "apex";
/// Directory name handwritten code.
pub const HWC_DIR: &str = "hwc";
/// Directory name for generated VM configuration files.
pub const VM_DIR: &str = "vm";
/// Directory name for generated service main files.
pub const SERVICES_DIR: &str = "services";

/// Generate rust middleware for each service bundle. Generated targets are written into respective folder inside `output_path`
pub fn generate_middleware(
    symbol_table: SymbolTable,
    catalog: vsidl_v1_parser::Catalog,
    cli: &Cli,
    filegroups: AndroidBpFileGroups,
) -> anyhow::Result<()> {
    let mut generator_state =
        GeneratorToolState::new(symbol_table, catalog, cli.clone(), filegroups);

    if let Some(chain) = GeneratorChainBuilder::new()
        .add_step(Box::new(InitializeHandlebars))
        .add_step(Box::new(CollectApexData))
        .add_step(Box::new(SetupOutputDirectory))
        .add_step(Box::new(GenerateMainAndroidBp))
        .add_step(Box::new(GenerateServiceBundle))
        .add_step(Box::new(GenerateRpc))
        .add_step(Box::new(GenerateDiagnostics))
        .add_step(Box::new(GenerateReadme))
        .add_step(Box::new(GenerateApexMetadata))
        .add_step(Box::new(GenerateOrchestrationConfigs))
        .add_step(Box::new(GenerateHealthConfigs))
        .add_step(Box::new(GenerateVsidlConfig))
        .add_step(Box::new(GenerateSomeipConfig))
        .add_step(Box::new(GenerateDiagnosticsConfig))
        .add_step(Box::new(GenerateAuthzConfigs))
        .add_step(Box::new(CopyApexOverrides))
        .add_step(Box::new(GenerateServices))
        .build()
    {
        chain.execute(&mut generator_state)?;
    }

    generator_state.finding_collector.print_findings();

    Ok(())
}

pub(crate) fn get_current_year() -> i32 {
    chrono::Utc::now().year()
}

pub(crate) fn extract_filename(path: &str) -> &str {
    let filename = match path.rsplit_once('/') {
        None => path,
        Some((_, suffix)) => suffix,
    };
    filename.strip_suffix(".proto").unwrap_or(filename)
}

pub(crate) fn get_rpc_crate_name(package: String, type_: String) -> String {
    format!("{package}_{type_}_rpc").replace('.', "_").to_snake_case()
}
