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
use crate::generator_step::GeneratorStepExecution;
use crate::generator_tool_state::GeneratorToolState;
use crate::steps::apex_data::*;
use anyhow::Result;
use heck::ToSnakeCase;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use vsidl_v1_parser::SymbolTable;
use vsidl_v1_parser::specific_symbols::{
    apex_symbol::ApexSymbol, service_bundle_manifest_symbol::ServiceBundleManifestSymbol,
    service_bundle_symbol::ServiceBundleSource, service_bundle_symbol::ServiceBundleSymbol,
};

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

        if !apex_symbols.is_empty() {
            for apex_symbol in apex_symbols {
                let data = self.collect_for_apex(state, apex_symbol)?;
                state.apex_data.push(data);
            }
        } else {
            let default_data = self.collect_default_apex_data(state)?;
            state.apex_data.push(default_data);
        }

        // Collect VM data independently of APEXes
        let mut service_bundles: Vec<_> = symbol_table
            .get_all_service_bundle_symbols()
            .iter()
            .map(|s| self.collect_service_bundle_data(state, s, None, ""))
            .collect();

        state.vms_data = self.collect_vms_data(symbol_table, &mut service_bundles, "");

        Ok(())
    }
}

impl CollectApexData {
    fn collect_for_apex(
        &self,
        state: &GeneratorToolState,
        apex_symbol: &ApexSymbol,
    ) -> Result<ApexData> {
        let symbol_table = &state.symbol_table;
        let package_name = apex_symbol.full_name(symbol_table);
        let short_name = package_name.clone();
        let base_package_name =
            package_name.rsplit_once('.').map(|(p, _)| p).unwrap_or(&package_name).to_string();
        let use_permissions = state.cli.target_api.to_lowercase() == "latest";

        let manifest_symbols = apex_symbol.service_bundle_manifests(symbol_table);
        let mut service_bundles = Vec::new();
        for manifest in manifest_symbols {
            let s = manifest.service_bundle(symbol_table).cloned().unwrap_or_else(|| {
                panic!(
                    "Service bundle '{}' in APEX '{}' not found or not linked correctly",
                    manifest.name,
                    apex_symbol.name()
                )
            });
            service_bundles.push(self.collect_service_bundle_data(
                state,
                &s,
                Some(manifest),
                &package_name,
            ));
        }

        let service_bundle_names = service_bundles.iter().map(|s| s.full_name.clone()).collect();
        let vms = self.collect_vms_data(symbol_table, &mut service_bundles, &package_name);
        let acls = self.collect_acl_data(symbol_table);
        let permissions = self.collect_permissions_data(symbol_table);
        let default_vm_name =
            package_name.rsplit_once('.').map(|(_, s)| s).unwrap_or(&package_name).to_string();
        let has_vsidl_config =
            service_bundles.iter().any(|s| s.resources.contains_key("vsidl_schema"));

        Ok(ApexData {
            year: get_current_year(),
            package_name,
            base_package_name,
            short_name,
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

    fn collect_default_apex_data(&self, state: &GeneratorToolState) -> Result<ApexData> {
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
        for s in service_bundles_symbols {
            service_bundles.push(self.collect_service_bundle_data(state, s, None, &package_name));
        }

        let service_bundle_names = service_bundles.iter().map(|s| s.full_name.clone()).collect();
        let vms = self.collect_vms_data(symbol_table, &mut service_bundles, &package_name);
        let acls = self.collect_acl_data(symbol_table);
        let permissions = self.collect_permissions_data(symbol_table);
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

    fn collect_service_bundle_data(
        &self,
        state: &GeneratorToolState,
        s: &ServiceBundleSymbol,
        manifest: Option<&ServiceBundleManifestSymbol>,
        package_name: &str,
    ) -> ServiceBundleApexData {
        let symbol_table = &state.symbol_table;
        let name = s.name();
        let full_name = s.full_name(symbol_table);
        let short_name = name.strip_prefix("ServiceBundle").unwrap_or(&name).to_snake_case();
        let snake_case_name = full_name.to_snake_case();

        let real_package_name = if let Some(m) = manifest {
            m.owning_apex(symbol_table).full_name(symbol_table)
        } else {
            let manifests = s.manifests(symbol_table);
            if let Some(m) = manifests.first() {
                m.owning_apex(symbol_table).full_name(symbol_table)
            } else {
                package_name.to_string()
            }
        };

        let mut data = ServiceBundleApexData {
            name: name.clone(),
            full_name: full_name.clone(),
            short_name: short_name.clone(),
            snake_case_name: snake_case_name.clone(),
            package_name: real_package_name.clone(),
            version_number: manifest.and_then(|m| m.version_number).unwrap_or(0),
            version_name: manifest
                .and_then(|m| m.version_name.as_ref())
                .cloned()
                .unwrap_or_else(|| "0.1 Alpha".to_string()),
            log_tag: manifest.and_then(|m| m.log_tag.clone()),
            native_library_path: manifest
                .and_then(|m| m.native_library_path.as_ref())
                .cloned()
                .unwrap_or_else(|| format!("lib64/libsdv_lm_{}.so", snake_case_name)),
            metadata: manifest
                .map(|m| {
                    m.metadata
                        .iter()
                        .map(|meta| MetadataData {
                            key: meta.key.clone(),
                            value: meta.value.clone(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            ..Default::default()
        };

        let config_configs = [
            (
                "orchestration",
                manifest.and_then(|m| m.orchestration.as_ref()),
                Some("orch"),
                Some("textproto"),
            ),
            (
                "authz",
                manifest.and_then(|m| m.authz.as_ref()),
                Some("permissions"),
                Some("textproto"),
            ),
            ("concal", manifest.and_then(|m| m.concal.as_ref()), None, None),
            ("preferences", manifest.and_then(|m| m.preferences.as_ref()), None, None),
            ("health", manifest.and_then(|m| m.health.as_ref()), Some("health"), Some("textproto")),
            (
                "diagnostics",
                manifest.and_then(|m| m.diagnostics.as_ref()),
                Some("diagnostics"),
                Some("binpb"),
            ),
            ("someip", manifest.and_then(|m| m.someip.as_ref()), Some("someip"), Some("binpb")),
            (
                "vsidl_schema",
                manifest.and_then(|m| m.vsidl_schema.as_ref()),
                Some("vsidl_schema"),
                Some("binpb"),
            ),
            ("scheduling", manifest.and_then(|m| m.scheduling.as_ref()), None, None),
        ];

        for (key, resource, _default_sub, default_ext) in config_configs {
            let src = resource.and_then(|r| r.src.clone());
            let dst = resource.and_then(|r| r.dst.clone());

            if src.is_none() && dst.is_none() {
                match key {
                    "diagnostics" => {
                        if s.diagnostics_info.is_none() {
                            continue;
                        }
                    }
                    "someip" => {
                        if state
                            .catalog
                            .catalog_vsidl_files
                            .iter()
                            .all(|(_, v)| v.some_ip_mapping.is_empty())
                        {
                            continue;
                        }
                    }
                    "vsidl_schema" => {
                        if s.publishers(symbol_table).is_empty()
                            && s.subscribers(symbol_table).is_empty()
                            && s.servers(symbol_table).is_empty()
                            && s.clients(symbol_table).is_empty()
                        {
                            continue;
                        }
                    }
                    _ => {}
                }
            }

            // Determine sub_dir and filename
            let (sub_dir, filename) = if let Some(d) = &dst {
                let (sd, f) = self.split_path(d);
                let sd = Some(match sd {
                    Some(s) => format!("{}/{}", name, s),
                    None => name.clone(),
                });
                (sd, f)
            } else {
                let fname = if let Some(s_path) = &src {
                    // No dst provided: extract filename from src
                    Path::new(s_path).file_name().unwrap().to_string_lossy().to_string()
                } else if let Some(de) = default_ext {
                    // No dst or src: use a simplified filename based on the configuration type.
                    // The directory path already identifies the service bundle.
                    let base = match key {
                        "orchestration" => "orchestrator",
                        "authz" => "permissions",
                        "health" => "health",
                        "diagnostics" => "diagnostics-config",
                        "someip" => "someip-config",
                        "vsidl_schema" => "vsidl-config",
                        _ => &short_name,
                    };
                    format!("{}.{}", base, de)
                } else {
                    "".to_string()
                };
                // Install directly under the service bundle directory in the APEX.
                let sd = Some(name.clone());
                (sd, fname)
            };

            // Determine the target_name
            let target_name = match key {
                "orchestration" => format!("{}.{}.orch.config", real_package_name, name),
                "authz" => format!("{}.{}.permissions.config", real_package_name, name),
                "health" => format!("{}.{}.health_config", real_package_name, name),
                _ => format!("{}.{}.{}", real_package_name, name, key),
            };

            // Assemble ResourceData
            let res_data = ResourceData { src, target_name, sub_dir, filename };

            // Special handling for health config
            if key == "health" && res_data.src.is_some() {
                data.health = Some(HealthConfigData::default());
            }

            // Insert into data map
            data.resources.insert(key.to_string(), res_data);
        }

        // For default config fallback, check if any instance has health config
        if data.health.is_none() && manifest.is_none() {
            for host in symbol_table.get_all_host_symbols() {
                for vm in host.vms(symbol_table) {
                    for instance in vm.service_bundle_instances(symbol_table) {
                        if let Some(sb) = instance.service_bundle(symbol_table) {
                            if sb.name() == data.name
                                && (instance.health.is_some() || !instance.qos.is_empty())
                            {
                                let h = instance.health.as_ref();
                                let q = &instance.qos;
                                data.health = Some(HealthConfigData {
                                    initial_delay_ms: h.map(|x| x.initial_delay_ms).unwrap_or(100),
                                    period_ms: h.map(|x| x.period_ms).unwrap_or(100),
                                    num_periods: h.map(|x| x.num_periods).unwrap_or(2),
                                    task_duration_ms: h.map(|x| x.task_duration_ms).unwrap_or(100),
                                    qos_topics: q
                                        .iter()
                                        .map(|qos| QosTopicConfigData {
                                            topic: qos.topic.clone(),
                                            qos_period_threshold_ms: qos
                                                .config
                                                .as_ref()
                                                .and_then(|c| c.qos_period_threshold_ms),
                                            qos_latency_threshold_ms: qos
                                                .config
                                                .as_ref()
                                                .and_then(|c| c.qos_latency_threshold_ms),
                                        })
                                        .collect(),
                                });
                                break;
                            }
                        }
                    }
                    if data.health.is_some() {
                        break;
                    }
                }
                if data.health.is_some() {
                    break;
                }
            }
        }

        data
    }

    fn collect_vms_data(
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

                        let mut h_data = HealthConfigData::default();

                        if let Some(h) = instance.health.as_ref() {
                            h_data.initial_delay_ms = h.initial_delay_ms;
                            h_data.period_ms = h.period_ms;
                            h_data.num_periods = h.num_periods;
                            h_data.task_duration_ms = h.task_duration_ms;
                        }

                        h_data.qos_topics = instance
                            .qos
                            .iter()
                            .map(|q| QosTopicConfigData {
                                topic: q.topic.clone(),
                                qos_period_threshold_ms: q
                                    .config
                                    .as_ref()
                                    .and_then(|c| c.qos_period_threshold_ms),
                                qos_latency_threshold_ms: q
                                    .config
                                    .as_ref()
                                    .and_then(|c| c.qos_latency_threshold_ms),
                            })
                            .collect();

                        // Only assign if at least one config source was present
                        if instance.health.is_some() || !instance.qos.is_empty() {
                            entry.health = Some(h_data.clone());
                            sb_data.health = Some(h_data);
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

    fn collect_acl_data(&self, symbol_table: &SymbolTable) -> AclData {
        if !symbol_table.uses_pdk29() {
            return AclData::default();
        }
        let mut message_unit_types_map: BTreeMap<String, AclUnitType> = BTreeMap::new();
        let mut message_service_units = Vec::new();

        let mut publishers = symbol_table.get_all_publisher_symbols();
        publishers.sort_by_cached_key(|p| {
            (
                p.message(symbol_table).name().to_string(),
                p.owning_service_bundle(symbol_table).full_name(symbol_table),
            )
        });

        for publisher in publishers {
            let message = publisher.message(symbol_table);
            let message_name = message.name().to_string();
            let publisher_bundle_fqn =
                publisher.owning_service_bundle(symbol_table).full_name(symbol_table);

            let unit_type =
                message_unit_types_map.entry(message_name.clone()).or_insert_with(|| AclUnitType {
                    name: message_name.clone(),
                    acl_name: format!(
                        "{}-topic-acl",
                        message_name.to_lowercase().replace('_', "-")
                    ),
                    members: BTreeSet::new(),
                });
            unit_type.members.insert(format!("*:{}", publisher_bundle_fqn));

            let channels_or_topics = if symbol_table.uses_pdk29() {
                publisher.channels(symbol_table)
            } else {
                publisher.topics(symbol_table)
            };

            for channel in channels_or_topics {
                let subscribers: BTreeSet<String> = message
                    .subscribers(symbol_table)
                    .iter()
                    .map(|s| {
                        format!(
                            "*:{}",
                            s.owning_service_bundle(symbol_table).full_name(symbol_table)
                        )
                    })
                    .collect();

                let service_unit_name = publisher.service_unit_name(symbol_table, &channel);
                message_service_units.push(AclServiceUnit {
                    name: service_unit_name.clone(),
                    acl_name: format!("{}-publisher-acl", service_unit_name.replace('_', "-")),
                    members: subscribers,
                });
            }
        }

        let mut rpc_unit_types_map: BTreeMap<String, AclUnitType> = BTreeMap::new();
        let mut rpc_service_units = Vec::new();

        let mut rpc_servers = symbol_table.get_all_rpc_server_symbols();
        rpc_servers.sort_by_cached_key(|s| {
            (
                s.service(symbol_table).name().to_string(),
                s.owning_service_bundle(symbol_table).full_name(symbol_table),
            )
        });

        for server in rpc_servers {
            let service = server.service(symbol_table);
            let service_name = service.name().to_string();
            let server_bundle_fqn =
                server.owning_service_bundle(symbol_table).full_name(symbol_table);

            let unit_type =
                rpc_unit_types_map.entry(service_name.clone()).or_insert_with(|| AclUnitType {
                    name: service_name.clone(),
                    acl_name: format!(
                        "{}-service-acl",
                        service_name.to_lowercase().replace('_', "-")
                    ),
                    members: BTreeSet::new(),
                });
            unit_type.members.insert(format!("*:{}", server_bundle_fqn));

            let clients: BTreeSet<String> = service
                .clients(symbol_table)
                .iter()
                .map(|c| {
                    format!("*:{}", c.owning_service_bundle(symbol_table).full_name(symbol_table))
                })
                .collect();

            let service_unit_name = server.service_unit_name(symbol_table);
            rpc_service_units.push(AclServiceUnit {
                name: service_unit_name.clone(),
                acl_name: format!("{}-client-acl", service_unit_name.replace('_', "-")),
                members: clients,
            });
        }

        AclData {
            message_unit_types: message_unit_types_map.into_values().collect(),
            message_service_units,
            rpc_unit_types: rpc_unit_types_map.into_values().collect(),
            rpc_service_units,
        }
    }

    fn collect_permissions_data(
        &self,
        symbol_table: &SymbolTable,
    ) -> BTreeMap<String, PermissionBundleData> {
        let mut permissions_map: BTreeMap<String, PermissionBundleData> = BTreeMap::new();
        if symbol_table.uses_pdk29() {
            return permissions_map;
        }

        for publisher in symbol_table.get_all_publisher_symbols() {
            let bundle_fqn = publisher.owning_service_bundle(symbol_table).full_name(symbol_table);
            let bundle_perms = permissions_map.entry(bundle_fqn).or_default();
            bundle_perms.publishers.push(PermissionPublisher {
                message: publisher.message(symbol_table).full_name(symbol_table),
                topics: publisher.topics(symbol_table),
                allow_all_topics: false,
            });
        }

        for subscriber in symbol_table.get_all_subscriber_symbols() {
            let bundle_fqn = subscriber.owning_service_bundle(symbol_table).full_name(symbol_table);
            let bundle_perms = permissions_map.entry(bundle_fqn).or_default();
            bundle_perms.subscribers.push(PermissionSubscriber {
                message: subscriber.message(symbol_table).full_name(symbol_table),
                topics: subscriber.topics(symbol_table),
                allow_all_topics: false,
            });
        }

        for server in symbol_table.get_all_rpc_server_symbols() {
            let bundle_fqn = server.owning_service_bundle(symbol_table).full_name(symbol_table);
            let bundle_perms = permissions_map.entry(bundle_fqn).or_default();
            bundle_perms.servers.push(PermissionServer {
                service: server.service(symbol_table).full_name(symbol_table),
                channels: vec![server.channel(symbol_table).name().to_string()],
                allow_all_channels: false,
            });
        }

        for client in symbol_table.get_all_rpc_client_symbols() {
            let bundle_fqn = client.owning_service_bundle(symbol_table).full_name(symbol_table);
            let bundle_perms = permissions_map.entry(bundle_fqn).or_default();
            bundle_perms.clients.push(PermissionClient {
                service: client.service(symbol_table).full_name(symbol_table),
                channels: vec![client.channel(symbol_table).name().to_string()],
                allow_all_channels: false,
            });
        }

        permissions_map
    }

    fn split_path(&self, path_str: &str) -> (Option<String>, String) {
        let path = Path::new(path_str);
        let filename = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let parent = path.parent().unwrap_or(Path::new(""));

        let mut sub_dir_str = parent.to_string_lossy().to_string();
        if sub_dir_str.starts_with("etc/") {
            sub_dir_str = sub_dir_str[4..].to_string();
        } else if sub_dir_str == "etc" {
            sub_dir_str = "".to_string();
        }

        let sub_dir =
            if sub_dir_str.is_empty() || sub_dir_str == "." { None } else { Some(sub_dir_str) };

        (sub_dir, filename)
    }
}
