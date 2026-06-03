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

use crate::steps::apex_data::{
    InstanceGroupApexData, OrchestrationStateApexData, ServiceBundleApexData,
    ServiceBundleInstanceApexData, VmApexData, VmGroupApexData,
};
use std::collections::BTreeMap;
use vsidl_v1_parser::SymbolTable;

pub struct VmCollector;

impl VmCollector {
    pub fn collect_vms_data(
        &self,
        symbol_table: &SymbolTable,
        service_bundles_data: &mut [ServiceBundleApexData],
        _package_name: &str,
    ) -> Vec<VmApexData> {
        let mut vms_data = Vec::new();
        for host in symbol_table.get_all_host_symbols() {
            for vm in host.vms(symbol_table) {
                let mut vm_instances_map: BTreeMap<String, ServiceBundleInstanceApexData> =
                    BTreeMap::new();
                for instance in vm.service_bundle_instances(symbol_table) {
                    let sb_name = if let Some(sb) = instance.service_bundle(symbol_table) {
                        sb.name().to_string()
                    } else {
                        // Fallback to name from AST if symbol is not linked
                        instance
                            .ast_node
                            .service_bundle_manifest
                            .rsplit_once('.')
                            .map(|(_, s)| s)
                            .unwrap_or(&instance.ast_node.service_bundle_manifest)
                            .to_string()
                    };

                    if let Some(sb_data) =
                        service_bundles_data.iter_mut().find(|s| s.name == sb_name)
                    {
                        let entry = vm_instances_map.entry(sb_name.clone()).or_insert_with(|| {
                            let orchestration =
                                sb_data.resources.get("orchestration").cloned().unwrap_or_default();

                            ServiceBundleInstanceApexData {
                                service_bundle: sb_name.clone(),
                                service_bundle_full_name: instance
                                    .ast_node
                                    .service_bundle_manifest
                                    .clone(),
                                package_name: sb_data.package_name.clone(),
                                instance_names: Vec::new(),
                                groups: Vec::new(),
                                retries: instance.orchestration.as_ref().and_then(|o| o.retries),
                                custom_modes: instance
                                    .orchestration
                                    .as_ref()
                                    .map(|o| o.custom_mode.clone())
                                    .unwrap_or_default(),
                                states: Vec::new(),
                                orchestration,
                                health_resource: sb_data
                                    .resources
                                    .get("health")
                                    .cloned()
                                    .unwrap_or_default(),
                                health: None,
                                qos: Vec::new(),
                            }
                        });

                        for name in &instance.name {
                            if !entry.instance_names.contains(name) {
                                entry.instance_names.push(name.clone());
                            }
                            if !sb_data.all_instances.contains(name) {
                                sb_data.all_instances.push(name.clone());
                            }
                        }

                        for g in instance.groups(symbol_table) {
                            entry.groups.push(InstanceGroupApexData {
                                name: g.name().clone(),
                                instance_names: instance.name.clone(),
                            });
                        }

                        if let Some(orch) = instance.orchestration.as_ref() {
                            for state in &orch.state {
                                entry.states.push(OrchestrationStateApexData {
                                    condition: state.condition.clone(),
                                    destroyed: state
                                        .instances_states
                                        .as_ref()
                                        .map(|is| is.destroy.clone())
                                        .unwrap_or_default(),
                                    started: state
                                        .instances_states
                                        .as_ref()
                                        .map(|is| is.start.clone())
                                        .unwrap_or_default(),
                                    created: state
                                        .instances_states
                                        .as_ref()
                                        .map(|is| is.create.clone())
                                        .unwrap_or_default(),
                                });
                            }
                        }

                        // Only assign if at least one config source was present
                        if instance.health.is_some() || !instance.qos.is_empty() {
                            let health_opt = if let Some(h) = instance.health.as_ref() {
                                Some(h.clone())
                            } else {
                                Some(vsidl_v1::syntax::host::vm::service_bundle_instance::Health::new())
                            };

                            entry.health = health_opt.clone();
                            entry.qos = instance.qos.clone();
                            sb_data.health = health_opt;
                            sb_data.qos = instance.qos.clone();
                        }
                    }
                }

                if !vm_instances_map.is_empty() {
                    let mut vm_groups_map: BTreeMap<String, VmGroupApexData> = BTreeMap::new();
                    for g in vm.groups(symbol_table) {
                        vm_groups_map.entry(g.name().clone()).or_insert_with(|| VmGroupApexData {
                            name: g.name().clone(),
                            subgroups: g
                                .subgroups(symbol_table)
                                .into_iter()
                                .map(|sg| sg.name().clone())
                                .collect(),
                        });
                    }
                    let mut vm_groups: Vec<_> = vm_groups_map.into_values().collect();
                    vm_groups.sort_by(|a, b| a.name.cmp(&b.name));

                    let mut vm_states = Vec::new();
                    if let Some(orch) = vm.orchestration.as_ref() {
                        for state in &orch.state {
                            vm_states.push(OrchestrationStateApexData {
                                condition: state.condition.clone(),
                                destroyed: state
                                    .groups_states
                                    .as_ref()
                                    .map(|is| is.destroy.clone())
                                    .unwrap_or_default(),
                                started: state
                                    .groups_states
                                    .as_ref()
                                    .map(|is| is.start.clone())
                                    .unwrap_or_default(),
                                created: state
                                    .groups_states
                                    .as_ref()
                                    .map(|is| is.create.clone())
                                    .unwrap_or_default(),
                            });
                        }
                    }

                    vms_data.push(VmApexData {
                        name: vm.name().clone(),
                        instances: vm_instances_map.into_values().collect(),
                        groups: vm_groups,
                        states: vm_states,
                    });
                }
            }
        }
        vms_data
    }
}
