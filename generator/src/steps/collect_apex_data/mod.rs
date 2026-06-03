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

pub mod apex_collector;
pub mod default_synthesizer;
pub mod vm_collector;

use crate::generator_step::GeneratorStepExecution;
use crate::generator_tool_state::GeneratorToolState;
use crate::steps::collect_apex_data::apex_collector::ApexCollector;
use crate::steps::collect_apex_data::default_synthesizer::DefaultSynthesizer;
use crate::steps::collect_apex_data::vm_collector::VmCollector;
use anyhow::Result;

pub struct CollectApexData;

impl GeneratorStepExecution for CollectApexData {
    fn should_run(&self, state: &GeneratorToolState) -> bool {
        state.cli.apex
            || !state.symbol_table.get_all_apex_symbols().is_empty()
            || !state.symbol_table.get_all_host_symbols().is_empty()
    }

    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        let symbol_table = &state.symbol_table;
        let apex_symbols = symbol_table.get_all_apex_symbols();

        let apex_collector = ApexCollector;
        if !apex_symbols.is_empty() {
            for apex_symbol in apex_symbols {
                let data = apex_collector.collect_for_apex(state, apex_symbol)?;
                state.apex_data.push(data);
            }
        } else {
            let default_data = DefaultSynthesizer.collect_default_apex_data(state)?;
            state.apex_data.push(default_data);
        }

        // Collect VM data independently of APEXes
        let mut service_bundles: Vec<_> = symbol_table
            .get_all_service_bundle_symbols()
            .iter()
            .map(|s| apex_collector.collect_service_bundle_data(state, s, None, ""))
            .collect();

        state.vms_data = VmCollector.collect_vms_data(symbol_table, &mut service_bundles, "");

        Ok(())
    }
}
