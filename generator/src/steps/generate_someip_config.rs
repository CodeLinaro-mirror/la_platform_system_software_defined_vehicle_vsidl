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

use crate::generator::APEX_DIR;
use crate::generator_step::GeneratorStepExecution;
use crate::generator_tool_state::GeneratorToolState;
use anyhow::Result;
use protobuf::Message;
use sdv_vsidl_flags::use_someip_syntax_v2;
use std::path::Path;
use vsidl_v1::id_mapping::MethodMapping;
use vsidl_v1::runtime_config::SomeipRuntimeConfig;
use vsidl_v1::syntax::VsidlEntry;
use vsidl_v1_parser::{Catalog, SymbolTable};

pub struct GenerateSomeipConfig;

impl GeneratorStepExecution for GenerateSomeipConfig {
    fn should_run(&self, state: &GeneratorToolState) -> bool {
        !state.cli.genrule() // Only run when generating genrules/configs
    }

    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        let mut catalog_copy;

        let catalog = if use_someip_syntax_v2() {
            catalog_copy = state.catalog.clone();
            Self::resolve_someip_v2_fqns(&mut catalog_copy, &state.symbol_table);
            &catalog_copy
        } else {
            &state.catalog
        };

        let someip_config = self.generate_some_ip_mapping(catalog)?;
        if someip_config.some_ip_mapping.is_empty() {
            return Ok(());
        }

        let bytes = someip_config.write_to_bytes()?;

        for apex in &state.apex_data {
            for sb in &apex.service_bundles {
                if let Some(res) = sb.resources.get("someip") {
                    let sb_dir = state
                        .cli
                        .output_path
                        .clone()
                        .unwrap_or_default()
                        .join(APEX_DIR)
                        .join(&apex.name)
                        .join(&sb.name);

                    let path = sb_dir.join(&res.filename);
                    std::fs::create_dir_all(path.parent().unwrap())?;
                    self.write_if_changed(&bytes, &path)?;
                }
            }
        }

        Ok(())
    }
}

impl GenerateSomeipConfig {
    fn write_if_changed(&self, bytes: &[u8], path: &Path) -> Result<()> {
        if let Ok(existing) = std::fs::read(path) {
            if existing == bytes {
                return Ok(());
            }
        }
        std::fs::write(path, bytes)?;
        Ok(())
    }

    fn generate_some_ip_mapping(
        &self,
        catalog: &vsidl_v1_parser::Catalog,
    ) -> Result<SomeipRuntimeConfig> {
        let mut someip_config = SomeipRuntimeConfig::new();
        for (_, vsidl_entry) in &catalog.catalog_vsidl_files {
            for someip_mapping in &vsidl_entry.some_ip_mapping {
                someip_config.some_ip_mapping.push(someip_mapping.clone())
            }
        }
        for vsidl_entry in &catalog.dependencies_vsidl_files {
            for someip_mapping in &vsidl_entry.some_ip_mapping {
                someip_config.some_ip_mapping.push(someip_mapping.clone())
            }
        }
        Ok(someip_config)
    }

    fn resolve_someip_v2_fqns(catalog: &mut Catalog, symbol_table: &SymbolTable) {
        for (_, entry) in &mut catalog.catalog_vsidl_files {
            Self::resolve_entry_someip_v2_fqns(entry, symbol_table);
        }
        for entry in &mut catalog.dependencies_vsidl_files {
            Self::resolve_entry_someip_v2_fqns(entry, symbol_table);
        }
    }

    fn resolve_entry_someip_v2_fqns(entry: &mut VsidlEntry, symbol_table: &SymbolTable) {
        let package = &entry.package;

        // 1. Resolve SomeIpToSdv mappings
        for someip_to_sdv in &mut entry.someip_to_sdv {
            for event in &mut someip_to_sdv.event {
                if let Some(pub_node) = event.publisher.as_mut() {
                    if let Some(fqn) =
                        Self::resolve_message_fqn(symbol_table, package, &pub_node.message)
                    {
                        pub_node.message = fqn;
                    }
                    if let Some(mapping) = pub_node.message_mapping.as_ref() {
                        if let Some(fqn) = Self::resolve_message_fqn(symbol_table, package, mapping)
                        {
                            pub_node.message_mapping = Some(fqn);
                        }
                    }
                }
            }

            for server in &mut someip_to_sdv.server {
                if let Some(fqn) = Self::resolve_service_fqn(symbol_table, package, &server.service)
                {
                    server.service = fqn;
                }
                for method in &mut server.method {
                    Self::resolve_method_mapping(method, symbol_table, package);
                }
            }

            for splittable_event in &mut someip_to_sdv.splittable_event {
                if let Some(fqn) = Self::resolve_message_fqn(
                    symbol_table,
                    package,
                    &splittable_event.event_message,
                ) {
                    splittable_event.event_message = fqn;
                }
            }
        }

        // 2. Resolve SdvToSomeIp mappings
        for sdv_to_someip in &mut entry.sdv_to_someip {
            for subscriber in &mut sdv_to_someip.subscriber {
                if let Some(fqn) =
                    Self::resolve_message_fqn(symbol_table, package, &subscriber.message)
                {
                    subscriber.message = fqn;
                }
                if let Some(mapping) = subscriber.message_mapping.as_ref() {
                    if let Some(fqn) = Self::resolve_message_fqn(symbol_table, package, mapping) {
                        subscriber.message_mapping = Some(fqn);
                    }
                }
            }

            for client in &mut sdv_to_someip.client {
                if let Some(fqn) = Self::resolve_service_fqn(symbol_table, package, &client.service)
                {
                    client.service = fqn;
                }
                for method in &mut client.method {
                    Self::resolve_method_mapping(method, symbol_table, package);
                }
            }
        }
    }

    fn resolve_method_mapping(
        method: &mut MethodMapping,
        symbol_table: &SymbolTable,
        package: &str,
    ) {
        if let Some(mapping) = method.service_arg_mapping.as_ref() {
            if let Some(fqn) = Self::resolve_message_fqn(symbol_table, package, mapping) {
                method.service_arg_mapping = Some(fqn);
            }
        }
        if let Some(mapping) = method.service_return_mapping.as_ref() {
            if let Some(fqn) = Self::resolve_message_fqn(symbol_table, package, mapping) {
                method.service_return_mapping = Some(fqn);
            }
        }
    }

    fn resolve_message_fqn(
        symbol_table: &SymbolTable,
        package: &str,
        name: &str,
    ) -> Option<String> {
        Self::resolve_scoped_fqn(package, name, |candidate| {
            symbol_table
                .resolve_proto_message_fqn(candidate)
                .first()
                .map(|sym| sym.full_name(symbol_table))
        })
    }

    fn resolve_service_fqn(
        symbol_table: &SymbolTable,
        package: &str,
        name: &str,
    ) -> Option<String> {
        Self::resolve_scoped_fqn(package, name, |candidate| {
            symbol_table
                .resolve_proto_rpc_service_fqn(candidate)
                .first()
                .map(|sym| sym.full_name(symbol_table))
        })
    }

    fn resolve_scoped_fqn<F>(package: &str, name: &str, resolve: F) -> Option<String>
    where
        F: Fn(&str) -> Option<String>,
    {
        let check =
            |candidate: &str| resolve(candidate).filter(|fqn| !fqn.is_empty() && fqn != name);

        // 1. Check bare name
        if let Some(fqn) = check(name) {
            return Some(fqn);
        }

        // 2. Walk up the package hierarchy
        let mut pkg = package;
        while !pkg.is_empty() {
            if let Some(fqn) = check(&format!("{pkg}.{name}")) {
                return Some(fqn);
            }
            pkg = match pkg.rfind('.') {
                Some(idx) => &pkg[..idx],
                None => break,
            };
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vsidl_generator_test_utils::{build_catalog, build_catalog_soa};

    #[test]
    fn test_generate_vsidl_runtime_config_generates_expected_someip_mappings() {
        // GIVEN
        let catalog = build_catalog();

        // WHEN
        let someip_mapping = GenerateSomeipConfig
            .generate_some_ip_mapping(&catalog)
            .expect("Failed to generate someip mappings");

        // THEN
        assert_eq!(someip_mapping.some_ip_mapping.len(), 1);
    }

    #[test]
    fn test_generate_someip_runtime_config_soa_generates_expected_mappings() {
        // GIVEN
        let catalog = build_catalog_soa();

        // WHEN
        let someip_config = GenerateSomeipConfig
            .generate_some_ip_mapping(&catalog)
            .expect("Failed to generate someip mappings");

        // THEN
        assert_eq!(someip_config.some_ip_mapping.len(), 2);

        let sdv_mapping = someip_config
            .some_ip_mapping
            .iter()
            .find_map(|mapping| match &mapping.mapping_type {
                Some(vsidl_v1::someip::some_ip_mapping::Mapping_type::SdvTypeMapping(tm)) => {
                    if tm.unit_type.as_ref().is_some_and(|ut| {
                        ut.package_name == "com.android.sdv.sample.someip"
                            && ut.type_name == "CounterLoadSoa"
                    }) {
                        Some(tm)
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .expect(
                "Failed to find someip mapping for com.android.sdv.sample.someip.CounterLoadSoa",
            );

        assert_eq!(
            sdv_mapping.unit_type.as_ref().unwrap().package_name,
            "com.android.sdv.sample.someip"
        );
        assert_eq!(sdv_mapping.unit_type.as_ref().unwrap().type_name, "CounterLoadSoa");
        assert_eq!(sdv_mapping.someip_service_id, 0x14);
        assert_eq!(sdv_mapping.version_major, 0x1);
        assert_eq!(sdv_mapping.version_minor, 0x0);

        let soa_mapping = sdv_mapping
            .service_oriented_mapping
            .as_ref()
            .expect("Failed to get service_oriented_mapping");

        let Some(vsidl_v1::someip::some_ip_mapping::sdv_type_mapping::service_oriented_mapping::Soa_mapping_type::PublicationMapping(publication_mapping)) =
            &soa_mapping.soa_mapping_type
        else {
            panic!("Expected PublicationMapping")
        };

        assert_eq!(publication_mapping.topic_mapping.len(), 1);
        let topic_mapping = &publication_mapping.topic_mapping[0];

        assert_eq!(topic_mapping.topic, "soa-topic");
        assert_eq!(topic_mapping.instance_id, 0x1);

        assert_eq!(topic_mapping.fire_and_forget_method.len(), 1);
        let ff_method = topic_mapping
            .fire_and_forget_method
            .first()
            .expect("Failed to get fire_and_forget_method");
        assert_eq!(ff_method.service_id, 0x3701);
        assert_eq!(ff_method.instance_id, 0x1000);
        assert_eq!(ff_method.version_major, 0x1);
        assert_eq!(ff_method.version_minor, 0x0);
        assert_eq!(ff_method.method_id, 0x1000);
    }

    #[test]
    fn test_resolve_someip_v2_fqns() {
        use vsidl_generator_test_utils::{build_catalog, form_bundles};
        use vsidl_v1::id_mapping::sdv_to_some_ip::{ChannelToSomeIpMapping, TopicToSomeIpMapping};
        use vsidl_v1::id_mapping::some_ip_to_sdv::{
            EventMapping, Publisher as SomeIpPublisher, RpcMapping, SplittableEvent,
        };
        use vsidl_v1::id_mapping::{SdvToSomeIp, SomeIpToSdv};

        let base_catalog = build_catalog();
        let (_, symbol_table) = form_bundles(&base_catalog);

        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "someip.rpc".to_string();

        let mut someip_to_sdv = SomeIpToSdv::new();
        let mut event_mapping = EventMapping::new();
        let mut pub_node = SomeIpPublisher::new();
        pub_node.message = "HelloMessageRequest".to_string();
        pub_node.message_mapping = Some("HelloMessageRequest".to_string());
        event_mapping.publisher = protobuf::MessageField::some(pub_node);
        someip_to_sdv.event.push(event_mapping);

        let mut rpc_node = RpcMapping::new();
        rpc_node.service = "HelloInterface".to_string();
        let mut method_mapping = MethodMapping::new();
        method_mapping.service_arg_mapping = Some("HelloMessageRequest".to_string());
        method_mapping.service_return_mapping = Some("HelloMessageResponse".to_string());
        rpc_node.method.push(method_mapping);
        someip_to_sdv.server.push(rpc_node);

        let mut splittable = SplittableEvent::new();
        splittable.event_message = "HelloMessageRequest".to_string();
        someip_to_sdv.splittable_event.push(splittable);

        vsidl_entry.someip_to_sdv.push(someip_to_sdv);

        let mut sdv_to_someip = SdvToSomeIp::new();
        let mut topic_mapping = TopicToSomeIpMapping::new();
        topic_mapping.message = "HelloMessageRequest".to_string();
        topic_mapping.message_mapping = Some("HelloMessageRequest".to_string());
        sdv_to_someip.subscriber.push(topic_mapping);

        let mut channel_mapping = ChannelToSomeIpMapping::new();
        channel_mapping.service = "HelloInterface".to_string();
        let mut ch_method_mapping = MethodMapping::new();
        ch_method_mapping.service_arg_mapping = Some("HelloMessageRequest".to_string());
        ch_method_mapping.service_return_mapping = Some("HelloMessageResponse".to_string());
        channel_mapping.method.push(ch_method_mapping);
        sdv_to_someip.client.push(channel_mapping);

        vsidl_entry.sdv_to_someip.push(sdv_to_someip);
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        GenerateSomeipConfig::resolve_someip_v2_fqns(&mut catalog, &symbol_table);

        let entry = &catalog.catalog_vsidl_files[0].1;
        let p = entry.someip_to_sdv[0].event[0].publisher.as_ref().unwrap();
        assert_eq!(p.message, "someip.rpc.HelloMessageRequest");
        assert_eq!(p.message_mapping.as_ref().unwrap(), "someip.rpc.HelloMessageRequest");

        let s = &entry.someip_to_sdv[0].server[0];
        assert_eq!(s.service, "someip.rpc.HelloInterface");
        assert_eq!(
            s.method[0].service_arg_mapping.as_ref().unwrap(),
            "someip.rpc.HelloMessageRequest"
        );
        assert_eq!(
            s.method[0].service_return_mapping.as_ref().unwrap(),
            "someip.rpc.HelloMessageResponse"
        );

        let sp = &entry.someip_to_sdv[0].splittable_event[0];
        assert_eq!(sp.event_message, "someip.rpc.HelloMessageRequest");

        let sub = &entry.sdv_to_someip[0].subscriber[0];
        assert_eq!(sub.message, "someip.rpc.HelloMessageRequest");
        assert_eq!(sub.message_mapping.as_ref().unwrap(), "someip.rpc.HelloMessageRequest");

        let cli = &entry.sdv_to_someip[0].client[0];
        assert_eq!(cli.service, "someip.rpc.HelloInterface");
        assert_eq!(
            cli.method[0].service_arg_mapping.as_ref().unwrap(),
            "someip.rpc.HelloMessageRequest"
        );
        assert_eq!(
            cli.method[0].service_return_mapping.as_ref().unwrap(),
            "someip.rpc.HelloMessageResponse"
        );
    }
}
