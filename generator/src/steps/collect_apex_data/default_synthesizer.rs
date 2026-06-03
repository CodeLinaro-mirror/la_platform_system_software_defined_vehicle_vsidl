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

use crate::generator::get_current_year;
use crate::generator_tool_state::GeneratorToolState;
use crate::steps::apex_data::ApexData;
use crate::steps::collect_apex_data::apex_collector::ApexCollector;
use crate::steps::collect_apex_data::vm_collector::VmCollector;
use anyhow::Result;
use vsidl_v1_parser::specific_symbols::service_bundle_symbol::ServiceBundleSource;

pub struct DefaultSynthesizer;

impl DefaultSynthesizer {
    pub fn collect_default_apex_data(&self, state: &GeneratorToolState) -> Result<ApexData> {
        let symbol_table = &state.symbol_table;
        let service_bundles_symbols: Vec<_> = symbol_table
            .get_all_service_bundle_symbols()
            .into_iter()
            .filter(|service_bundle| service_bundle.source == ServiceBundleSource::CATALOG)
            .collect();

        if service_bundles_symbols.is_empty() {
            anyhow::bail!("No service bundles found in the catalog.");
        }

        let package_name = service_bundles_symbols[0].package(symbol_table);
        let base_package_name =
            package_name.rsplit_once('.').map(|(p, _)| p).unwrap_or(&package_name).to_string();
        let use_permissions = state.cli.target_api.to_lowercase() == "latest";

        let mut service_bundles = Vec::new();
        let apex_collector = ApexCollector;
        for s in service_bundles_symbols {
            service_bundles.push(apex_collector.collect_service_bundle_data(
                state,
                s,
                None,
                &package_name,
            ));
        }

        let service_bundle_names = service_bundles.iter().map(|s| s.full_name.clone()).collect();
        let vms = VmCollector.collect_vms_data(symbol_table, &mut service_bundles, &package_name);
        let acls = apex_collector.collect_acl_data(symbol_table);
        let permissions = apex_collector.collect_permissions_data(symbol_table);
        let default_vm_name =
            package_name.rsplit_once('.').map(|(_, s)| s).unwrap_or(&package_name).to_string();
        let has_vsidl_config =
            service_bundles.iter().any(|s| s.resources.contains_key("vsidl_schema"));

        Ok(ApexData {
            year: get_current_year(),
            package_name,
            base_package_name,
            short_name: "".to_string(), // Default config doesn't use short_name for dir
            service_bundle_names,
            service_bundles,
            vms,
            acls,
            permissions,
            use_permissions,
            generate_vm_configs: true,
            has_vsidl_config,
            default_vm_name,
        })
    }
}
