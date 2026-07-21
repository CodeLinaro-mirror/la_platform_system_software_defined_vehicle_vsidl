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
use anyhow::Result;
use heck::ToSnakeCase;
use protobuf::Message;
use protobuf::descriptor::FileDescriptorProto;
use sdv_proto_utils::MessageSize;
use sdv_vsidl_common::WELLKNOWN_PROTOS_TO_DESCRIPTOR;
use std::collections::HashMap;
use std::path::Path;
use vsidl_v1::runtime_config::VsidlRuntimeConfig;
use vsidl_v1::runtime_config::vsidl_runtime_config::unit_type_descriptor_mapping::Archetype_metadata as ArchetypeMetadata;
use vsidl_v1::runtime_config::vsidl_runtime_config::{
    FieldSizeConstraint, MessageDescriptorMapping, RpcMetadata, RpcMethodMapping, TopicMetadata,
    UnitTypeDescriptorMapping,
};
use vsidl_v1_parser::specific_symbols::proto_message_symbol::ProtoMessageSymbol;
use vsidl_v1_parser::specific_symbols::proto_publication_symbol::ProtoPublicationSymbol;
use vsidl_v1_parser::specific_symbols::proto_rpc_service_symbol::ProtoRpcServiceSymbol;
use vsidl_v1_parser::specific_symbols::publisher_symbol::PublisherSymbol;
use vsidl_v1_parser::specific_symbols::service_bundle_symbol::{
    ServiceBundleSource, ServiceBundleSymbol,
};
use vsidl_v1_parser::{Catalog, ProtoMessage, SymbolTable};

const VSIDL_SYNTAX_PROTO: &str = "sdv/vsidl/v1/syntax.proto";
const VSIDL_ANNOTATIONS_PROTO: &str = "sdv/vsidl/v1/annotations.proto";
const DIAG_SYNTAX_PROTO: &str = "sdv/diagnostics/v1/diagnostics_syntax.proto";
const DIAG_ANNOTATIONS_PROTO: &str = "sdv/diagnostics/v1/diagnostics.proto";

#[derive(Debug, Eq, PartialEq, Hash)]
struct UnitType {
    /// Package name
    pub package: String,
    /// [Owning] Service bundle name
    pub service_bundle: String,
    /// Type name
    pub typename: String,
}

impl From<(&ProtoMessageSymbol, &SymbolTable)> for UnitType {
    fn from((symbol, symbol_table): (&ProtoMessageSymbol, &SymbolTable)) -> UnitType {
        UnitType {
            package: symbol.package(symbol_table).clone(),
            service_bundle: "".to_string(), // deprecated
            typename: symbol.name().clone(),
        }
    }
}

impl From<(&ProtoPublicationSymbol, &SymbolTable)> for UnitType {
    fn from((symbol, symbol_table): (&ProtoPublicationSymbol, &SymbolTable)) -> UnitType {
        UnitType {
            package: symbol.package(symbol_table).clone(),
            service_bundle: "".to_string(), // deprecated
            typename: symbol.name().clone(),
        }
    }
}

impl From<(&ProtoRpcServiceSymbol, &SymbolTable)> for UnitType {
    fn from((symbol, symbol_table): (&ProtoRpcServiceSymbol, &SymbolTable)) -> UnitType {
        UnitType {
            package: symbol.package(symbol_table).clone(),
            service_bundle: "".to_string(), // deprecated
            typename: symbol.name().clone(),
        }
    }
}

pub struct GenerateVsidlConfig;

impl GeneratorStepExecution for GenerateVsidlConfig {
    fn should_run(&self, state: &GeneratorToolState) -> bool {
        !state.cli.genrule() // Only run when generating genrules/configs
    }

    fn action(&self, state: &mut GeneratorToolState) -> Result<()> {
        let symbol_table = &state.symbol_table;
        let catalog = &state.catalog;

        let bundles: Vec<ServiceBundleSymbol> =
            symbol_table.get_all_service_bundle_symbols().into_iter().cloned().collect();

        // VM level config (full catalog)
        if !bundles.is_empty() {
            let full_catalog_config = self.generate_vsidl_runtime_config(
                catalog,
                symbol_table,
                &bundles,
                &state.cli.target_api,
            )?;
            let full_catalog_bytes = full_catalog_config.write_to_bytes()?;

            if !state.vms_data.is_empty() {
                for vm in &state.vms_data {
                    let vm_dir = state
                        .cli
                        .output_path
                        .clone()
                        .unwrap_or_default()
                        .join(VM_DIR)
                        .join(vm.name.to_snake_case());
                    let path = vm_dir.join("vsidl-config.binpb");
                    std::fs::create_dir_all(path.parent().unwrap())?;
                    self.write_if_changed(&full_catalog_bytes, &path)?;
                }
            } else if let Some(apex_data) = state.apex_data.first() {
                let vm_dir = state
                    .cli
                    .output_path
                    .clone()
                    .unwrap_or_default()
                    .join(VM_DIR)
                    .join(apex_data.default_vm_name.to_snake_case());
                let path = vm_dir.join("vsidl-config.binpb");
                std::fs::create_dir_all(path.parent().unwrap())?;
                self.write_if_changed(&full_catalog_bytes, &path)?;
            }
        }

        // APEX level config
        for apex in &state.apex_data {
            let filtered_bundles: Vec<ServiceBundleSymbol> = apex
                .service_bundles
                .iter()
                .filter_map(|sb_data| {
                    bundles.iter().find(|b| b.full_name(symbol_table) == sb_data.full_name).cloned()
                })
                // Full Catalog VSIDL Configs also include dependency catalogs,
                // APEX-level and service bundle level configs only consider the
                // main catalog
                .filter(|bundle| bundle.source == ServiceBundleSource::CATALOG)
                .collect();

            if filtered_bundles.is_empty() {
                continue;
            }

            let runtime_config = self.generate_vsidl_runtime_config(
                catalog,
                symbol_table,
                &filtered_bundles,
                &state.cli.target_api,
            )?;

            if runtime_config.unit_type_mapping.is_empty()
                && runtime_config.descriptor_mapping.is_empty()
                && runtime_config.file_descriptor_proto.is_empty()
            {
                continue;
            }

            let bytes = runtime_config.write_to_bytes()?;

            let apex_dir =
                state.cli.output_path.clone().unwrap_or_default().join(APEX_DIR).join(&apex.name);
            let apex_path = apex_dir.join("vsidl-config.binpb");
            std::fs::create_dir_all(&apex_dir)?;
            self.write_if_changed(&bytes, &apex_path)?;

            for sb in &apex.service_bundles {
                if let Some(res) = sb.resources.get("vsidl_schema") {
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

impl GenerateVsidlConfig {
    fn write_if_changed(&self, bytes: &[u8], path: &Path) -> Result<()> {
        if let Ok(existing) = std::fs::read(path) {
            if existing == bytes {
                return Ok(());
            }
        }
        std::fs::write(path, bytes)?;
        Ok(())
    }

    fn generate_vsidl_runtime_config(
        &self,
        catalog: &Catalog,
        symbol_table: &SymbolTable,
        bundles: &[ServiceBundleSymbol],
        target_api: &str,
    ) -> Result<VsidlRuntimeConfig> {
        let mut vsidl_runtime_config = VsidlRuntimeConfig::new();
        let mut unit_type_cache = HashMap::new();
        for service_bundle_symbol in bundles {
            self.add_unit_types_from_service_bundle(
                service_bundle_symbol.clone(),
                symbol_table,
                &mut unit_type_cache,
                target_api,
            );
        }
        for (unit_type, archetype_metadata) in &unit_type_cache {
            let mut unit_type_descriptor_mapping = UnitTypeDescriptorMapping::new();
            unit_type_descriptor_mapping.package_name.clone_from(&unit_type.package);
            unit_type_descriptor_mapping.service_bundle_name.clone_from(&unit_type.service_bundle);
            unit_type_descriptor_mapping.type_name.clone_from(&unit_type.typename);
            unit_type_descriptor_mapping.archetype_metadata = Some(archetype_metadata.clone());

            vsidl_runtime_config.unit_type_mapping.push(unit_type_descriptor_mapping);
        }

        let mut proto_filename_to_descriptor = HashMap::new();
        for (_, file_descriptor_proto) in &catalog.proto_descriptors {
            proto_filename_to_descriptor.insert(
                file_descriptor_proto.name.as_ref().unwrap().to_string(),
                file_descriptor_proto.clone(),
            );
        }
        // All FileDescriptorProto objects used by the catalog, indexed by their file name. When parsing all service bundles in the catalog, the FileDescriptorProto values of this map should be equivalent
        // to the FileDescriptorProto values in `catalog.proto_descriptors`
        let mut fd_protos_cache = HashMap::new();
        // All top level proto messages used by the catalog and the name of the file that contains their proto definition
        let mut message_cache = HashMap::new();
        for service_bundle in bundles {
            self.add_schemas_from_service_bundle(
                service_bundle.clone(),
                symbol_table,
                &proto_filename_to_descriptor,
                &mut fd_protos_cache,
                &mut message_cache,
                target_api,
            );
        }

        for (message_name, proto_filename) in &message_cache {
            let mut message_descriptor_mapping = MessageDescriptorMapping::new();
            message_descriptor_mapping.message_name.clone_from(message_name);
            message_descriptor_mapping.file_name.clone_from(proto_filename);

            vsidl_runtime_config.descriptor_mapping.push(message_descriptor_mapping);
        }

        for file_descriptor_proto in fd_protos_cache.values() {
            vsidl_runtime_config.file_descriptor_proto.push(file_descriptor_proto.clone());
        }
        Ok(vsidl_runtime_config)
    }

    fn add_unit_types_from_service_bundle(
        &self,
        service_bundle: ServiceBundleSymbol,
        symbol_table: &SymbolTable,
        unit_type_cache: &mut HashMap<UnitType, ArchetypeMetadata>,
        target_api: &str,
    ) {
        for publisher in &service_bundle.publishers(symbol_table) {
            match target_api {
                "latest" | "26q2" => {
                    let message = publisher.message(symbol_table);
                    let unit_type = UnitType::from((message, symbol_table));
                    let msg_name =
                        format!("{}.{}", &message.package(symbol_table), &unit_type.typename);
                    self.add_unit_type_from_message(
                        Some(publisher),
                        unit_type,
                        symbol_table,
                        unit_type_cache,
                        msg_name,
                        message.max_size.clone().expect("max_size should be set"),
                    );
                }
                "pdk29" => {
                    let publication = publisher.publication(symbol_table);
                    let unit_type = UnitType::from((publication, symbol_table));
                    self.add_unit_type_from_publication(
                        publisher,
                        unit_type,
                        symbol_table,
                        unit_type_cache,
                    );
                }
                // Handled in initialize_handlebars.rs
                _ => unreachable!("Invalid target API {target_api}"),
            }
        }
        for subscriber in &service_bundle.subscribers(symbol_table) {
            match target_api {
                "latest" | "26q2" => {
                    let publisher =
                        subscriber.topic_symbols(symbol_table).iter().find_map(|topic_symbol| {
                            topic_symbol.publishers(symbol_table).first().cloned()
                        });
                    let message = subscriber.message(symbol_table);
                    let unit_type = UnitType::from((message, symbol_table));
                    let msg_name =
                        format!("{}.{}", &message.package(symbol_table), &unit_type.typename);
                    self.add_unit_type_from_message(
                        publisher,
                        unit_type,
                        symbol_table,
                        unit_type_cache,
                        msg_name,
                        message.max_size.clone().expect("max_size should be set"),
                    );
                }
                "pdk29" => {
                    let publisher = subscriber
                        .publication(symbol_table)
                        .publishers(symbol_table)
                        .first()
                        .cloned();
                    if let Some(publisher) = publisher {
                        let publication = publisher.publication(symbol_table);
                        let unit_type = UnitType::from((publication, symbol_table));
                        self.add_unit_type_from_publication(
                            publisher,
                            unit_type,
                            symbol_table,
                            unit_type_cache,
                        );
                    }
                }
                // Handled in initialize_handlebars.rs
                _ => unreachable!("Invalid target API {target_api}"),
            };
        }
        for server in &service_bundle.servers(symbol_table) {
            self.add_unit_type_from_rpc_definition(
                server.service(symbol_table),
                symbol_table,
                unit_type_cache,
            );
        }
        for client in &service_bundle.clients(symbol_table) {
            self.add_unit_type_from_rpc_definition(
                client.service(symbol_table),
                symbol_table,
                unit_type_cache,
            );
        }
    }

    fn add_unit_type_from_rpc_definition(
        &self,
        rpc_service: &ProtoRpcServiceSymbol,
        symbol_table: &SymbolTable,
        unit_type_cache: &mut HashMap<UnitType, ArchetypeMetadata>,
    ) {
        let unit_type = UnitType::from((rpc_service, symbol_table));
        if let std::collections::hash_map::Entry::Vacant(entry) = unit_type_cache.entry(unit_type) {
            self.insert_rpc_metadata(rpc_service, entry);
        }
    }

    fn add_unit_type_from_message(
        &self,
        publisher: Option<&PublisherSymbol>,
        unit_type: UnitType,
        symbol_table: &SymbolTable,
        unit_type_cache: &mut HashMap<UnitType, ArchetypeMetadata>,
        message_name: String,
        message_size: MessageSize,
    ) {
        if let std::collections::hash_map::Entry::Vacant(entry) = unit_type_cache.entry(unit_type) {
            self.insert_topic_metadata_from_message(
                message_name,
                publisher,
                symbol_table,
                message_size,
                entry,
            );
        }
    }

    fn add_unit_type_from_publication(
        &self,
        publisher: &PublisherSymbol,
        unit_type: UnitType,
        symbol_table: &SymbolTable,
        unit_type_cache: &mut HashMap<UnitType, ArchetypeMetadata>,
    ) {
        let publication = publisher.publication(symbol_table);
        let message_name =
            format!("{}.{}", &publication.package(symbol_table), &unit_type.typename);
        if let std::collections::hash_map::Entry::Vacant(entry) = unit_type_cache.entry(unit_type) {
            self.insert_topic_metadata(message_name, publication, entry);
        }
    }

    fn insert_topic_metadata(
        &self,
        message_name: String,
        publication: &ProtoPublicationSymbol,
        entry: std::collections::hash_map::VacantEntry<UnitType, ArchetypeMetadata>,
    ) {
        let mut topic_metadata = TopicMetadata::new();
        topic_metadata.message_name = message_name;
        topic_metadata.message_size = publication.message_size.size as u32;
        topic_metadata.message_count = publication.message_count;
        topic_metadata.field_size_constraint = publication
            .message_size
            .size_constraints
            .iter()
            .map(|(k, v)| {
                let mut size_constraint = FieldSizeConstraint::new();
                let repeated_max_count = v.repeated_max_count.unwrap_or(0);
                let variable_type_max_size = v.variable_type_max_size.unwrap_or(0);
                size_constraint.repeated_max_count = repeated_max_count as u32;
                size_constraint.variable_type_max_size = variable_type_max_size as u32;
                (k.clone(), size_constraint)
            })
            .collect::<HashMap<String, FieldSizeConstraint>>();
        let unit_type_archetype = ArchetypeMetadata::TopicMetadata(topic_metadata);
        entry.insert(unit_type_archetype);
    }

    fn insert_topic_metadata_from_message(
        &self,
        message_name: String,
        publisher: Option<&PublisherSymbol>,
        symbol_table: &SymbolTable,
        message_size: MessageSize,
        entry: std::collections::hash_map::VacantEntry<UnitType, ArchetypeMetadata>,
    ) {
        let max_message_count = match publisher {
            Some(p) => p
                .message(symbol_table)
                .publishers(symbol_table)
                .into_iter()
                .map(|pub_instance| pub_instance.capacity)
                .max()
                .expect("Expect publisher to be defined"),
            None => 2, // minimum valid message_count
        };
        let mut topic_metadata = TopicMetadata::new();
        topic_metadata.message_name = message_name;
        topic_metadata.message_size = message_size.size as u32;
        topic_metadata.message_count = max_message_count;
        topic_metadata.field_size_constraint = message_size
            .size_constraints
            .iter()
            .map(|(k, v)| {
                let mut size_constraint = FieldSizeConstraint::new();
                let repeated_max_count = v.repeated_max_count.unwrap_or(0);
                let variable_type_max_size = v.variable_type_max_size.unwrap_or(0);
                size_constraint.repeated_max_count = repeated_max_count as u32;
                size_constraint.variable_type_max_size = variable_type_max_size as u32;
                (k.clone(), size_constraint)
            })
            .collect::<HashMap<String, FieldSizeConstraint>>();
        let unit_type_archetype = ArchetypeMetadata::TopicMetadata(topic_metadata);
        entry.insert(unit_type_archetype);
    }

    fn insert_rpc_metadata(
        &self,
        service: &ProtoRpcServiceSymbol,
        entry: std::collections::hash_map::VacantEntry<UnitType, ArchetypeMetadata>,
    ) {
        let mut rpc_metadata = RpcMetadata::new();
        let mut method_mapping = Vec::new();
        for rpc_method in &service.method {
            let mut rpc_method_mapping = RpcMethodMapping::new();
            rpc_method_mapping.method_name.clone_from(&rpc_method.name.clone().unwrap());
            rpc_method_mapping.argument_message_name =
                rpc_method.input_type.clone().unwrap().trim_start_matches('.').to_string();
            rpc_method_mapping.return_message_name =
                rpc_method.output_type.clone().unwrap().trim_start_matches('.').to_string();
            method_mapping.push(rpc_method_mapping);
        }
        rpc_metadata.method_mapping = method_mapping;
        let unit_type_archetype = ArchetypeMetadata::RpcMetadata(rpc_metadata);
        entry.insert(unit_type_archetype);
    }

    fn add_schemas_from_service_bundle(
        &self,
        service_bundle: ServiceBundleSymbol,
        symbol_table: &SymbolTable,
        proto_filename_to_descriptor: &HashMap<String, FileDescriptorProto>,
        fd_protos_cache: &mut HashMap<String, FileDescriptorProto>,
        message_cache: &mut HashMap<String, String>,
        target_api: &str,
    ) {
        for publisher in &service_bundle.publishers(symbol_table) {
            let (message_name, proto_file_name) = match target_api {
                "latest" | "26q2" => {
                    let message = publisher.message(symbol_table);
                    (message.full_name(symbol_table), message.proto_metadata.filename.clone())
                }
                "pdk29" => {
                    let publication = publisher.publication(symbol_table);
                    (
                        publication.full_name(symbol_table),
                        publication.proto_metadata.filename.clone(),
                    )
                }
                // Handled in initialize_handlebars.rs
                _ => unreachable!("Invalid target API {target_api}"),
            };

            self.add_fd_protos_from_publication(
                message_name,
                proto_file_name,
                proto_filename_to_descriptor,
                fd_protos_cache,
                message_cache,
            );
        }
        for subscriber in &service_bundle.subscribers(symbol_table) {
            let (message_name, proto_file_name) = match target_api {
                "latest" | "26q2" => {
                    let message = subscriber.message(symbol_table);
                    (message.full_name(symbol_table), message.proto_metadata.filename.clone())
                }
                "pdk29" => {
                    let publication = subscriber.publication(symbol_table);
                    (
                        publication.full_name(symbol_table),
                        publication.proto_metadata.filename.clone(),
                    )
                }
                // Handled in initialize_handlebars.rs
                _ => unreachable!("Invalid target API {target_api}"),
            };
            self.add_fd_protos_from_publication(
                message_name,
                proto_file_name,
                proto_filename_to_descriptor,
                fd_protos_cache,
                message_cache,
            );
        }
        for server in &service_bundle.servers(symbol_table) {
            self.add_fd_protos_from_rpc_service(
                server.service(symbol_table),
                symbol_table,
                proto_filename_to_descriptor,
                fd_protos_cache,
                message_cache,
            );
        }
        for client in &service_bundle.clients(symbol_table) {
            self.add_fd_protos_from_rpc_service(
                client.service(symbol_table),
                symbol_table,
                proto_filename_to_descriptor,
                fd_protos_cache,
                message_cache,
            );
        }

        if let Some(diagnostics_info) = &service_bundle.diagnostics_info {
            for data_item in &diagnostics_info.data_items {
                self.add_proto_message_schema(
                    &data_item.message.proto_message,
                    proto_filename_to_descriptor,
                    fd_protos_cache,
                    message_cache,
                );
            }

            for routine in &diagnostics_info.routines {
                self.add_proto_message_schema(
                    &routine.start_method_info.request_message.proto_message,
                    proto_filename_to_descriptor,
                    fd_protos_cache,
                    message_cache,
                );
                self.add_proto_message_schema(
                    &routine.start_method_info.response_message.proto_message,
                    proto_filename_to_descriptor,
                    fd_protos_cache,
                    message_cache,
                );
                self.add_proto_message_schema(
                    &routine.stop_method_info.request_message.proto_message,
                    proto_filename_to_descriptor,
                    fd_protos_cache,
                    message_cache,
                );
                self.add_proto_message_schema(
                    &routine.stop_method_info.response_message.proto_message,
                    proto_filename_to_descriptor,
                    fd_protos_cache,
                    message_cache,
                );
                self.add_proto_message_schema(
                    &routine.result_method_info.request_message.proto_message,
                    proto_filename_to_descriptor,
                    fd_protos_cache,
                    message_cache,
                );
                self.add_proto_message_schema(
                    &routine.result_method_info.response_message.proto_message,
                    proto_filename_to_descriptor,
                    fd_protos_cache,
                    message_cache,
                );
            }

            for event in &diagnostics_info.events {
                self.add_proto_message_schema(
                    &event.extended_data_message.proto_message,
                    proto_filename_to_descriptor,
                    fd_protos_cache,
                    message_cache,
                )
            }

            for io_control in &diagnostics_info.io_controls {
                self.add_proto_message_schema(
                    &io_control.message.proto_message,
                    proto_filename_to_descriptor,
                    fd_protos_cache,
                    message_cache,
                )
            }
        }
    }

    fn add_proto_message_schema(
        &self,
        proto_message: &ProtoMessage,
        proto_filename_to_descriptor: &HashMap<String, FileDescriptorProto>,
        fd_protos_cache: &mut HashMap<String, FileDescriptorProto>,
        message_cache: &mut HashMap<String, String>,
    ) {
        let proto_file_name = &proto_message.proto_metadata.filename;
        let message_name = format!("{}.{}", &proto_message.package, &proto_message.name);

        if WELLKNOWN_PROTOS_TO_DESCRIPTOR.get(proto_file_name).is_none() {
            message_cache.insert(message_name, proto_file_name.clone());
        }

        self.fill_file_descriptor_and_dependencies(
            proto_file_name.clone(),
            proto_filename_to_descriptor,
            fd_protos_cache,
        );
    }

    // fill the `fd_protos_cache` with the file descriptor proto for the given file name,
    // along with all of its dependencies
    fn fill_file_descriptor_and_dependencies(
        &self,
        file_name: String,
        proto_filename_to_descriptor: &HashMap<String, FileDescriptorProto>,
        fd_protos_cache: &mut HashMap<String, FileDescriptorProto>,
    ) {
        if !fd_protos_cache.contains_key(&file_name) {
            let Some(file_descriptor_proto) = proto_filename_to_descriptor.get(&file_name) else {
                eprintln!("WARNING: Could not find file descriptor proto for file {file_name:?}");
                return;
            };
            for dependency in &file_descriptor_proto.dependency {
                // Don't include VSIDL and well-known protos in the runtime config,
                // as they can be referenced directly by VSIDL provider
                if dependency != VSIDL_SYNTAX_PROTO
                    && dependency != VSIDL_ANNOTATIONS_PROTO
                    && dependency != DIAG_SYNTAX_PROTO
                    && dependency != DIAG_ANNOTATIONS_PROTO
                    && WELLKNOWN_PROTOS_TO_DESCRIPTOR.get(dependency).is_none()
                {
                    self.fill_file_descriptor_and_dependencies(
                        dependency.clone(),
                        proto_filename_to_descriptor,
                        fd_protos_cache,
                    );
                }
            }
            if WELLKNOWN_PROTOS_TO_DESCRIPTOR.get(&file_name).is_none() {
                fd_protos_cache.insert(file_name.clone(), file_descriptor_proto.clone());
            }
        }
    }

    fn add_fd_protos_from_publication(
        &self,
        message_name: String,
        proto_file_name: String,
        proto_filename_to_descriptor: &HashMap<String, FileDescriptorProto>,
        fd_protos_cache: &mut HashMap<String, FileDescriptorProto>,
        message_cache: &mut HashMap<String, String>,
    ) {
        if WELLKNOWN_PROTOS_TO_DESCRIPTOR.get(&proto_file_name).is_none() {
            message_cache.insert(message_name, proto_file_name.clone());
        }

        self.fill_file_descriptor_and_dependencies(
            proto_file_name,
            proto_filename_to_descriptor,
            fd_protos_cache,
        );
    }

    fn add_fd_protos_from_rpc_service(
        &self,
        service: &ProtoRpcServiceSymbol,
        symbol_table: &SymbolTable,
        proto_filename_to_descriptor: &HashMap<String, FileDescriptorProto>,
        fd_protos_cache: &mut HashMap<String, FileDescriptorProto>,
        message_cache: &mut HashMap<String, String>,
    ) {
        let message_name = service.full_name(symbol_table);
        let proto_file_name = service.proto_metadata.filename.clone();
        if WELLKNOWN_PROTOS_TO_DESCRIPTOR.get(&proto_file_name).is_none() {
            message_cache.insert(message_name, proto_file_name.clone());
        }

        self.fill_file_descriptor_and_dependencies(
            proto_file_name,
            proto_filename_to_descriptor,
            fd_protos_cache,
        );

        for method in &service.method {
            let input_type = method.input_type.clone().unwrap();
            let input_message_name = input_type.trim_start_matches('.');
            let input_message_symbols = service
                .enclosing_scope(symbol_table)
                .resolve_proto_message(symbol_table, input_message_name);
            let input_message_symbol = input_message_symbols.first().unwrap();
            let input_proto_file_name = input_message_symbol.proto_metadata.filename.clone();

            if WELLKNOWN_PROTOS_TO_DESCRIPTOR.get(&input_proto_file_name).is_none() {
                message_cache.insert(input_message_name.to_string(), input_proto_file_name.clone());
            }

            self.fill_file_descriptor_and_dependencies(
                input_proto_file_name,
                proto_filename_to_descriptor,
                fd_protos_cache,
            );

            let output_type = method.output_type.clone().unwrap();
            let output_message_name = output_type.trim_start_matches('.');
            let output_message_symbols = service
                .enclosing_scope(symbol_table)
                .resolve_proto_message(symbol_table, output_message_name);
            let output_message_symbol = output_message_symbols.first().unwrap();
            let output_proto_file_name = output_message_symbol.proto_metadata.filename.clone();

            if WELLKNOWN_PROTOS_TO_DESCRIPTOR.get(&output_proto_file_name).is_none() {
                message_cache
                    .insert(output_message_name.to_string(), output_proto_file_name.clone());
            }
            self.fill_file_descriptor_and_dependencies(
                output_proto_file_name,
                proto_filename_to_descriptor,
                fd_protos_cache,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steps::apex_data::{ApexData, ResourceData, ServiceBundleApexData};
    use anyhow::Context;
    use clap::Parser;
    use googletest::prelude::*;
    use std::fs;
    use std::path::{Path, PathBuf};
    use tempfile::tempdir;
    use vsidl_generator_test_utils::{
        build_catalog, build_catalog_soa, form_bundles, form_bundles_soa,
    };
    use vsidl_v1::runtime_config::VsidlRuntimeConfig;
    use vsidl_v1::runtime_config::vsidl_runtime_config::unit_type_descriptor_mapping::Archetype_metadata;
    use vsidl_v1::runtime_config::vsidl_runtime_config::{
        MessageDescriptorMapping, RpcMetadata, RpcMethodMapping, TopicMetadata,
        UnitTypeDescriptorMapping,
    };
    use vsidlc_cli::{AndroidBpFileGroups, Cli};

    const LEGACY_API: &str = "pdk29";

    static TIRE_PACKAGE: &str = "sdv.transmission";
    static TIRE_TYPE: &str = "TirePressure";
    static TIRE_RANGE_TYPE: &str = "TirePressureRange";
    static TIRE_PROTO_NAME: &str = "tire.proto";

    static TIRE2_PACKAGE: &str = "sdv.transmission2";
    static TIRE2_TYPE: &str = "OtherTirePressure";
    static TIRE2_RANGE_TYPE: &str = "OtherTirePressureRange";
    static TIRE2_PROTO_NAME: &str = "other_tire.proto";

    static NESTED_PROTO_NAME: &str = "nested.proto";

    static HELLO_SERVICE_PACKAGE: &str = "someip.rpc";
    static HELLO_INTERFACE_TYPE: &str = "HelloInterface";
    static HELLO_SERVICE_PROTO: &str = "hello_rpc.proto";
    static HELLO_MESSAGES_PROTO: &str = "hello_messages.proto";

    static DIAGNOSTIC_MESSAGES_PROTO: &str = "diagnostics_messages.proto";

    fn read_proto_from_file<T: Message>(path: &Path) -> anyhow::Result<T> {
        let content = fs::read(path).with_context(|| format!("Failed to read file: {path:#?}"))?;
        T::parse_from_bytes(&content)
            .with_context(|| format!("Failed to parse proto from file: {path:#?}"))
    }

    fn generate_vsidl_config(
        catalog: &Catalog,
        symbol_table: &SymbolTable,
        bundles: &[ServiceBundleSymbol],
    ) -> anyhow::Result<VsidlRuntimeConfig> {
        GenerateVsidlConfig.generate_vsidl_runtime_config(
            catalog,
            symbol_table,
            bundles,
            LEGACY_API,
        )
    }

    #[test]
    fn test_generate_vsidl_runtime_config_succeeds() {
        // GIVEN
        let catalog = build_catalog();
        let (bundles, symbol_table) = form_bundles(&catalog);
        // WHEN/THEN
        assert!(generate_vsidl_config(&catalog, &symbol_table, &bundles).is_ok());
    }

    #[test]
    fn test_generate_vsidl_runtime_config_generates_expected_unit_type_mappings() {
        // GIVEN
        let catalog = build_catalog();
        let (bundles, symbol_table) = form_bundles(&catalog);
        // WHEN
        let vsidl_config = generate_vsidl_config(&catalog, &symbol_table, &bundles)
            .expect("Failed to generate VSIDL runtime config");

        // THEN
        assert_eq!(vsidl_config.unit_type_mapping.len(), 9);
        assert_that!(
            vsidl_config.unit_type_mapping,
            contains_each![
                eq(&UnitTypeDescriptorMapping {
                    package_name: TIRE_PACKAGE.to_string(),
                    service_bundle_name: "".to_string(), // deprecated
                    type_name: TIRE_TYPE.to_string(),
                    archetype_metadata: Some(Archetype_metadata::TopicMetadata(TopicMetadata {
                        message_name: format!("{TIRE_PACKAGE}.{TIRE_TYPE}"),
                        message_size: 14, // 5 bytes for each uint32 (2) + 1 for each data tag less than 16 (3) + 1 byte for length segment for nested message of size less than 2^7
                        message_count: 8,
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
                eq(&UnitTypeDescriptorMapping {
                    package_name: TIRE_PACKAGE.to_string(),
                    service_bundle_name: "".to_string(), // deprecated
                    type_name: TIRE_RANGE_TYPE.to_string(),
                    archetype_metadata: Some(Archetype_metadata::TopicMetadata(TopicMetadata {
                        message_name: format!("{TIRE_PACKAGE}.{TIRE_RANGE_TYPE}"),
                        message_size: 6, // 5 bytes for an enum + 1 for data tag less than 16
                        message_count: 8,
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
                eq(&UnitTypeDescriptorMapping {
                    package_name: TIRE2_PACKAGE.to_string(),
                    service_bundle_name: "".to_string(), // deprecated
                    type_name: TIRE2_TYPE.to_string(),
                    archetype_metadata: Some(Archetype_metadata::TopicMetadata(TopicMetadata {
                        message_name: format!("{TIRE2_PACKAGE}.{TIRE2_TYPE}"),
                        message_size: 6, // 5 bytes for a uint32 + 1 for data tag less than 16
                        message_count: 8,
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
                eq(&UnitTypeDescriptorMapping {
                    package_name: TIRE2_PACKAGE.to_string(),
                    service_bundle_name: "".to_string(), // deprecated
                    type_name: TIRE2_RANGE_TYPE.to_string(),
                    archetype_metadata: Some(Archetype_metadata::TopicMetadata(TopicMetadata {
                        message_name: format!("{TIRE2_PACKAGE}.{TIRE2_RANGE_TYPE}"),
                        message_size: 6, // 5 bytes for an enum + 1 for data tag less than 16
                        message_count: 8,
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
                eq(&UnitTypeDescriptorMapping {
                    package_name: HELLO_SERVICE_PACKAGE.to_string(),
                    service_bundle_name: "".to_string(), // deprecated
                    type_name: HELLO_INTERFACE_TYPE.to_string(),
                    archetype_metadata: Some(Archetype_metadata::RpcMetadata(RpcMetadata {
                        method_mapping: vec![
                            RpcMethodMapping {
                                method_name: "SayHello".to_string(),
                                argument_message_name: "someip.rpc.HelloMessageRequest".to_string(),
                                return_message_name: "someip.rpc.HelloMessageResponse".to_string(),
                                ..Default::default()
                            },
                            RpcMethodMapping {
                                method_name: "Foo".to_string(),
                                argument_message_name: "google.protobuf.Empty".to_string(),
                                return_message_name: "google.protobuf.BoolValue".to_string(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
            ]
        );
    }

    #[test]
    fn test_generate_vsidl_runtime_config_generates_expected_message_descriptor_mappings() {
        // GIVEN
        let catalog = build_catalog();
        let (bundles, symbol_table) = form_bundles(&catalog);
        // WHEN
        let vsidl_config = generate_vsidl_config(&catalog, &symbol_table, &bundles)
            .expect("Failed to generate VSIDL runtime config");

        // THEN
        assert_eq!(vsidl_config.descriptor_mapping.len(), 26);
        assert_that!(
            vsidl_config.descriptor_mapping,
            contains_each![
                eq(&MessageDescriptorMapping {
                    message_name: format!("{TIRE_PACKAGE}.{TIRE_TYPE}"),
                    file_name: TIRE_PROTO_NAME.to_string(),
                    ..Default::default()
                }),
                eq(&MessageDescriptorMapping {
                    message_name: format!("{TIRE_PACKAGE}.{TIRE_RANGE_TYPE}"),
                    file_name: TIRE_PROTO_NAME.to_string(),
                    ..Default::default()
                }),
                eq(&MessageDescriptorMapping {
                    message_name: format!("{TIRE2_PACKAGE}.{TIRE2_TYPE}"),
                    file_name: TIRE2_PROTO_NAME.to_string(),
                    ..Default::default()
                }),
                eq(&MessageDescriptorMapping {
                    message_name: format!("{TIRE2_PACKAGE}.{TIRE2_RANGE_TYPE}"),
                    file_name: TIRE2_PROTO_NAME.to_string(),
                    ..Default::default()
                }),
                eq(&MessageDescriptorMapping {
                    message_name: "someip.rpc.HelloInterface".to_string(),
                    file_name: HELLO_SERVICE_PROTO.to_string(),
                    ..Default::default()
                }),
                eq(&MessageDescriptorMapping {
                    message_name: "someip.rpc.HelloMessageRequest".to_string(),
                    file_name: HELLO_MESSAGES_PROTO.to_string(),
                    ..Default::default()
                }),
                eq(&MessageDescriptorMapping {
                    message_name: "someip.rpc.HelloMessageResponse".to_string(),
                    file_name: HELLO_MESSAGES_PROTO.to_string(),
                    ..Default::default()
                }),
                eq(&MessageDescriptorMapping {
                    message_name: "diagnostics.DataItem".to_string(),
                    file_name: DIAGNOSTIC_MESSAGES_PROTO.to_string(),
                    ..Default::default()
                }),
                eq(&MessageDescriptorMapping {
                    message_name: "diagnostics.RoutineRequest".to_string(),
                    file_name: DIAGNOSTIC_MESSAGES_PROTO.to_string(),
                    ..Default::default()
                }),
                eq(&MessageDescriptorMapping {
                    message_name: "diagnostics.IoData".to_string(),
                    file_name: DIAGNOSTIC_MESSAGES_PROTO.to_string(),
                    ..Default::default()
                }),
                eq(&MessageDescriptorMapping {
                    message_name: "diagnostics.EventData".to_string(),
                    file_name: DIAGNOSTIC_MESSAGES_PROTO.to_string(),
                    ..Default::default()
                }),
            ]
        );
    }

    #[test]
    fn test_generate_vsidl_runtime_config_generates_expected_file_descriptor_protos() {
        // GIVEN
        let catalog = build_catalog();
        let (bundles, symbol_table) = form_bundles(&catalog);
        // WHEN
        let vsidl_config = generate_vsidl_config(&catalog, &symbol_table, &bundles)
            .expect("Failed to generate VSIDL runtime config");

        // THEN
        assert_eq!(vsidl_config.file_descriptor_proto.len(), 11);
        let descriptor_names = vsidl_config
            .file_descriptor_proto
            .iter()
            .map(|fd_proto| fd_proto.name.clone().unwrap())
            .collect::<Vec<String>>();
        assert_that!(
            descriptor_names,
            contains_each![
                eq(&TIRE_PROTO_NAME.to_string()),
                eq(&TIRE2_PROTO_NAME.to_string()),
                eq(&NESTED_PROTO_NAME.to_string()),
                eq(&HELLO_SERVICE_PROTO.to_string()),
                eq(&HELLO_MESSAGES_PROTO.to_string()),
                eq(&DIAGNOSTIC_MESSAGES_PROTO.to_string())
            ]
        );
    }

    fn generate_vsidl_config_soa(
        catalog: &Catalog,
        symbol_table: &SymbolTable,
        bundles: &[ServiceBundleSymbol],
    ) -> anyhow::Result<VsidlRuntimeConfig> {
        GenerateVsidlConfig.generate_vsidl_runtime_config(catalog, symbol_table, bundles, "latest")
    }

    #[test]
    fn test_generate_vsidl_runtime_config_soa_succeeds() {
        // GIVEN
        let catalog = build_catalog_soa();
        let (bundles, symbol_table) = form_bundles_soa(&catalog);

        // WHEN/THEN
        assert!(generate_vsidl_config_soa(&catalog, &symbol_table, &bundles).is_ok());
    }

    #[test]
    fn test_generate_vsidl_runtime_config_soa_generates_expected_unit_type_mappings() {
        // GIVEN
        let catalog = build_catalog_soa();
        let (bundles, symbol_table) = form_bundles_soa(&catalog);

        // WHEN
        let vsidl_config = generate_vsidl_config_soa(&catalog, &symbol_table, &bundles)
            .expect("Failed to generate VSIDL runtime config");

        // THEN
        assert_eq!(vsidl_config.unit_type_mapping.len(), 2);
        assert_that!(
            vsidl_config.unit_type_mapping,
            contains_each![
                eq(&UnitTypeDescriptorMapping {
                    package_name: "sdv.tests.soa.transmission".to_string(),
                    service_bundle_name: "".to_string(),
                    type_name: "TirePressure".to_string(),
                    archetype_metadata: Some(Archetype_metadata::TopicMetadata(TopicMetadata {
                        message_name: "sdv.tests.soa.transmission.TirePressure".to_string(),
                        message_size: 6,
                        message_count: 124,
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
                eq(&UnitTypeDescriptorMapping {
                    package_name: "sdv.tests.soa.transmission".to_string(),
                    service_bundle_name: "".to_string(),
                    type_name: "TireTemperature".to_string(),
                    archetype_metadata: Some(Archetype_metadata::TopicMetadata(TopicMetadata {
                        message_name: "sdv.tests.soa.transmission.TireTemperature".to_string(),
                        message_size: 6,
                        message_count: 4,
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
            ]
        );
    }

    #[test]
    fn test_generate_vsidl_runtime_config_soa_generates_expected_message_descriptor_mappings() {
        // GIVEN
        let catalog = build_catalog_soa();
        let (bundles, symbol_table) = form_bundles_soa(&catalog);

        // WHEN
        let vsidl_config = generate_vsidl_config_soa(&catalog, &symbol_table, &bundles)
            .expect("Failed to generate VSIDL runtime config");

        // THEN
        assert_eq!(vsidl_config.descriptor_mapping.len(), 2);
        assert_that!(
            vsidl_config.descriptor_mapping,
            contains_each![
                eq(&MessageDescriptorMapping {
                    message_name: "sdv.tests.soa.transmission.TirePressure".to_string(),
                    file_name: "tire.proto".to_string(),
                    ..Default::default()
                }),
                eq(&MessageDescriptorMapping {
                    message_name: "sdv.tests.soa.transmission.TireTemperature".to_string(),
                    file_name: "tire.proto".to_string(),
                    ..Default::default()
                }),
            ]
        );
    }

    #[test]
    fn test_generate_vsidl_runtime_config_soa_generates_expected_file_descriptor_protos() {
        // GIVEN
        let catalog = build_catalog_soa();
        let (bundles, symbol_table) = form_bundles_soa(&catalog);

        // WHEN
        let vsidl_config = generate_vsidl_config_soa(&catalog, &symbol_table, &bundles)
            .expect("Failed to generate VSIDL runtime config");

        // THEN
        assert_eq!(vsidl_config.file_descriptor_proto.len(), 1);
        let descriptor_names = vsidl_config
            .file_descriptor_proto
            .iter()
            .map(|fd_proto| fd_proto.name.clone().unwrap())
            .collect::<Vec<String>>();
        assert_that!(descriptor_names, contains_each![eq(&TIRE_PROTO_NAME.to_string()),]);
    }

    #[test]
    fn test_generate_runtime_config_specific_bundle_is_isolated_for_diagnostics_service() {
        // GIVEN
        let catalog = build_catalog();
        let (bundles, symbol_table) = form_bundles(&catalog);
        let bundle_name = "DiagnosticsService";

        let filtered_bundles: Vec<_> =
            bundles.iter().filter(|b| b.name == bundle_name).cloned().collect();

        // WHEN
        let vsidl_config = GenerateVsidlConfig
            .generate_vsidl_runtime_config(&catalog, &symbol_table, &filtered_bundles, LEGACY_API)
            .unwrap();

        // THEN
        assert_eq!(
            vsidl_config.unit_type_mapping.len(),
            4,
            "Expected 4 unit types for the 4 diagnostic servers. More Unit type mappings were found, meaning other bundles were processed."
        );
        let message_names: Vec<String> =
            vsidl_config.descriptor_mapping.iter().map(|m| m.message_name.clone()).collect();
        assert_that!(
            message_names,
            contains_each![
                eq("diagnostics.DataItem"),
                eq("diagnostics.RoutineRequest"),
                eq("diagnostics.IoData"),
                eq("diagnostics.EventData")
            ]
        );
    }

    #[test]
    fn test_generate_runtime_config_specific_bundle_is_isolated_for_manager() {
        // GIVEN
        let catalog = build_catalog();
        let (bundles, symbol_table) = form_bundles(&catalog);
        let bundle_name = "Manager";

        let filtered_bundles: Vec<_> =
            bundles.iter().filter(|b| b.name == bundle_name).cloned().collect();

        // WHEN
        let vsidl_config = GenerateVsidlConfig
            .generate_vsidl_runtime_config(&catalog, &symbol_table, &filtered_bundles, LEGACY_API)
            .unwrap();

        // THEN
        // 1. Check unit types: Should only contain "TirePressure" topic
        assert_eq!(vsidl_config.unit_type_mapping.len(), 1);
        assert_that!(
            vsidl_config.unit_type_mapping,
            unordered_elements_are![eq(&UnitTypeDescriptorMapping {
                package_name: TIRE_PACKAGE.to_string(),
                service_bundle_name: "".to_string(), // deprecated
                type_name: TIRE_TYPE.to_string(),
                archetype_metadata: Some(Archetype_metadata::TopicMetadata(TopicMetadata {
                    message_name: format!("{TIRE_PACKAGE}.{TIRE_TYPE}"),
                    message_size: 14,
                    message_count: 8,
                    ..Default::default()
                })),
                ..Default::default()
            }),]
        );
    }

    #[test]
    fn test_generate_runtime_config_specific_bundle_is_isolated_for_monitor() {
        // GIVEN
        let catalog = build_catalog();
        let (bundles, symbol_table) = form_bundles(&catalog);
        let bundle_name = "Monitor";

        let filtered_bundles: Vec<_> =
            bundles.iter().filter(|b| b.name == bundle_name).cloned().collect();

        // WHEN
        let vsidl_config = GenerateVsidlConfig
            .generate_vsidl_runtime_config(&catalog, &symbol_table, &filtered_bundles, LEGACY_API)
            .unwrap();

        // THEN
        // 1. Check unit types: Should contain *both* unit types from tire.proto
        assert_eq!(vsidl_config.unit_type_mapping.len(), 2);
        assert_that!(
            vsidl_config.unit_type_mapping,
            unordered_elements_are![
                eq(&UnitTypeDescriptorMapping {
                    package_name: TIRE_PACKAGE.to_string(),
                    service_bundle_name: "".to_string(), // deprecated
                    type_name: "TirePressureRange".to_string(),
                    archetype_metadata: Some(Archetype_metadata::TopicMetadata(TopicMetadata {
                        message_name: format!("{TIRE_PACKAGE}.TirePressureRange"),
                        message_size: 6,
                        message_count: 8,
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
                eq(&UnitTypeDescriptorMapping {
                    package_name: TIRE_PACKAGE.to_string(),
                    service_bundle_name: "".to_string(), // deprecated
                    type_name: TIRE_TYPE.to_string(),
                    archetype_metadata: Some(Archetype_metadata::TopicMetadata(TopicMetadata {
                        message_name: format!("{TIRE_PACKAGE}.{TIRE_TYPE}"),
                        message_size: 14,
                        message_count: 8,
                        ..Default::default()
                    })),
                    ..Default::default()
                })
            ]
        );
    }

    #[test]
    fn test_generate_runtime_config_specific_bundle_is_isolated_for_hello_service() {
        // GIVEN
        let catalog = build_catalog();
        let (bundles, symbol_table) = form_bundles(&catalog);
        let bundle_name = "HelloService";

        let filtered_bundles: Vec<_> =
            bundles.iter().filter(|b| b.name == bundle_name).cloned().collect();

        // WHEN
        let vsidl_config = GenerateVsidlConfig
            .generate_vsidl_runtime_config(&catalog, &symbol_table, &filtered_bundles, LEGACY_API)
            .unwrap();

        // THEN
        // 1. Check unit types: Should only contain "HelloInterface" RPC
        assert_eq!(vsidl_config.unit_type_mapping.len(), 1);
        assert_that!(
            vsidl_config.unit_type_mapping,
            unordered_elements_are![eq(&UnitTypeDescriptorMapping {
                package_name: HELLO_SERVICE_PACKAGE.to_string(),
                service_bundle_name: "".to_string(), // deprecated
                type_name: HELLO_INTERFACE_TYPE.to_string(),
                archetype_metadata: Some(Archetype_metadata::RpcMetadata(RpcMetadata {
                    method_mapping: vec![
                        RpcMethodMapping {
                            method_name: "SayHello".to_string(),
                            argument_message_name: "someip.rpc.HelloMessageRequest".to_string(),
                            return_message_name: "someip.rpc.HelloMessageResponse".to_string(),
                            ..Default::default()
                        },
                        RpcMethodMapping {
                            method_name: "Foo".to_string(),
                            argument_message_name: "google.protobuf.Empty".to_string(),
                            return_message_name: "google.protobuf.BoolValue".to_string(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                })),
                ..Default::default()
            }),]
        );
    }

    #[test]
    fn test_generate_runtime_config_specific_package_only_sdv_transmission() {
        // GIVEN
        let catalog = build_catalog();
        let (bundles, symbol_table) = form_bundles(&catalog);
        let package_name = TIRE_PACKAGE;

        let filtered_bundles: Vec<_> =
            bundles.iter().filter(|b| b.package(&symbol_table) == package_name).cloned().collect();

        // WHEN
        let vsidl_config = GenerateVsidlConfig
            .generate_vsidl_runtime_config(&catalog, &symbol_table, &filtered_bundles, LEGACY_API)
            .unwrap();

        // THEN
        // 1. Check unit types: Should contain *both* bundles from the package
        assert_eq!(vsidl_config.unit_type_mapping.len(), 2);
        assert_that!(
            vsidl_config.unit_type_mapping,
            unordered_elements_are![
                eq(&UnitTypeDescriptorMapping {
                    package_name: TIRE_PACKAGE.to_string(),
                    service_bundle_name: "".to_string(), // deprecated
                    type_name: TIRE_TYPE.to_string(),
                    archetype_metadata: Some(Archetype_metadata::TopicMetadata(TopicMetadata {
                        message_name: format!("{TIRE_PACKAGE}.{TIRE_TYPE}"),
                        message_size: 14,
                        message_count: 8,
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
                eq(&UnitTypeDescriptorMapping {
                    package_name: TIRE_PACKAGE.to_string(),
                    service_bundle_name: "".to_string(), // deprecated
                    type_name: "TirePressureRange".to_string(),
                    archetype_metadata: Some(Archetype_metadata::TopicMetadata(TopicMetadata {
                        message_name: format!("{TIRE_PACKAGE}.TirePressureRange"),
                        message_size: 6,
                        message_count: 8,
                        ..Default::default()
                    })),
                    ..Default::default()
                })
            ]
        );
    }

    #[test]
    fn test_write_bytes_to_file_writes_new_file() {
        // GIVEN
        let dir = tempdir().expect("Failed to create temp dir");
        let file_path = dir.path().join("test.bin");
        let content = b"hello world";

        // WHEN
        let step = GenerateVsidlConfig;
        let result = step.write_if_changed(content, &file_path);

        // THEN
        assert!(result.is_ok());
        let read_content = fs::read(&file_path).expect("Failed to read file");
        assert_eq!(read_content, content);
    }

    #[test]
    fn test_write_bytes_to_file_overwrites_different_content() {
        // GIVEN
        let dir = tempdir().expect("Failed to create temp dir");
        let file_path = dir.path().join("test.bin");
        fs::write(&file_path, b"initial content").expect("Failed to write initial file");
        let new_content = b"new content";

        // WHEN
        let step = GenerateVsidlConfig;
        let result = step.write_if_changed(new_content, &file_path);

        // THEN
        assert!(result.is_ok());
        let read_content = fs::read(&file_path).expect("Failed to read file");
        assert_eq!(read_content, new_content);
    }

    #[test]
    fn test_write_bytes_to_file_skips_identical_content() {
        // GIVEN
        let dir = tempdir().expect("Failed to create temp dir");
        let file_path = dir.path().join("test.bin");
        let content = b"same content";

        let step = GenerateVsidlConfig;
        step.write_if_changed(content, &file_path).expect("First write failed");
        let metadata_before = fs::metadata(&file_path).unwrap();

        std::thread::sleep(std::time::Duration::from_millis(10));

        // WHEN
        let result = step.write_if_changed(content, &file_path);

        // THEN
        assert!(result.is_ok());
        let metadata_after = fs::metadata(&file_path).unwrap();
        assert_eq!(metadata_before.modified().unwrap(), metadata_after.modified().unwrap());
    }

    #[test]
    fn test_read_proto_from_file_fails_for_bad_data() {
        // GIVEN
        let dir = tempdir().expect("Failed to create temp dir");
        let file_path = dir.path().join("bad.bin");
        fs::write(&file_path, b"this is not a proto").unwrap();

        // WHEN
        let result = read_proto_from_file::<VsidlRuntimeConfig>(&file_path);

        // THEN
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Failed to parse proto"));
    }

    #[test]
    fn test_read_proto_from_file_fails_for_missing_file() {
        // GIVEN
        let dir = tempdir().expect("Failed to create temp dir");
        let file_path = dir.path().join("missing.bin");

        // WHEN
        let result = read_proto_from_file::<VsidlRuntimeConfig>(&file_path);

        // THEN
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Failed to read file"));
    }

    #[test]
    fn test_generate_runtime_config_specific_bundle_is_isolated_for_other_manager() {
        // GIVEN
        let catalog = build_catalog();
        let (bundles, symbol_table) = form_bundles(&catalog);
        let bundle_name = "OtherManager";

        let filtered_bundles: Vec<_> =
            bundles.iter().filter(|b| b.name == bundle_name).cloned().collect();

        // WHEN
        let vsidl_config = GenerateVsidlConfig
            .generate_vsidl_runtime_config(&catalog, &symbol_table, &filtered_bundles, LEGACY_API)
            .unwrap();

        // THEN
        assert_eq!(vsidl_config.unit_type_mapping.len(), 1);
        assert_that!(
            vsidl_config.unit_type_mapping,
            unordered_elements_are![eq(&UnitTypeDescriptorMapping {
                package_name: TIRE2_PACKAGE.to_string(),
                service_bundle_name: "".to_string(),
                type_name: TIRE2_TYPE.to_string(),
                archetype_metadata: Some(Archetype_metadata::TopicMetadata(TopicMetadata {
                    message_name: format!("{TIRE2_PACKAGE}.{TIRE2_TYPE}"),
                    message_size: 6,
                    message_count: 8,
                    ..Default::default()
                })),
                ..Default::default()
            }),]
        );
    }

    #[test]
    fn test_generate_runtime_config_specific_bundle_is_isolated_for_other_monitor() {
        // GIVEN
        let catalog = build_catalog();
        let (bundles, symbol_table) = form_bundles(&catalog);
        let bundle_name = "OtherMonitor";

        let filtered_bundles: Vec<_> =
            bundles.iter().filter(|b| b.name == bundle_name).cloned().collect();

        // WHEN
        let vsidl_config = GenerateVsidlConfig
            .generate_vsidl_runtime_config(&catalog, &symbol_table, &filtered_bundles, LEGACY_API)
            .unwrap();

        // THEN
        assert_eq!(vsidl_config.unit_type_mapping.len(), 2);
        assert_that!(
            vsidl_config.unit_type_mapping,
            unordered_elements_are![
                eq(&UnitTypeDescriptorMapping {
                    package_name: TIRE2_PACKAGE.to_string(),
                    service_bundle_name: "".to_string(),
                    type_name: TIRE2_RANGE_TYPE.to_string(),
                    archetype_metadata: Some(Archetype_metadata::TopicMetadata(TopicMetadata {
                        message_name: format!("{TIRE2_PACKAGE}.{TIRE2_RANGE_TYPE}"),
                        message_size: 6,
                        message_count: 8,
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
                eq(&UnitTypeDescriptorMapping {
                    package_name: TIRE2_PACKAGE.to_string(),
                    service_bundle_name: "".to_string(),
                    type_name: TIRE2_TYPE.to_string(),
                    archetype_metadata: Some(Archetype_metadata::TopicMetadata(TopicMetadata {
                        message_name: format!("{TIRE2_PACKAGE}.{TIRE2_TYPE}"),
                        message_size: 6,
                        message_count: 8,
                        ..Default::default()
                    })),
                    ..Default::default()
                })
            ]
        );
    }

    #[test]
    fn test_generate_runtime_config_specific_package_only_hello_service() {
        // GIVEN
        let catalog = build_catalog();
        let (bundles, symbol_table) = form_bundles(&catalog);
        let package_name = HELLO_SERVICE_PACKAGE;

        let filtered_bundles: Vec<_> =
            bundles.iter().filter(|b| b.package(&symbol_table) == package_name).cloned().collect();

        // WHEN
        let vsidl_config = GenerateVsidlConfig
            .generate_vsidl_runtime_config(&catalog, &symbol_table, &filtered_bundles, LEGACY_API)
            .unwrap();

        // THEN
        assert_eq!(vsidl_config.unit_type_mapping.len(), 1);
        assert_that!(
            vsidl_config.unit_type_mapping,
            unordered_elements_are![eq(&UnitTypeDescriptorMapping {
                package_name: HELLO_SERVICE_PACKAGE.to_string(),
                service_bundle_name: "".to_string(),
                type_name: HELLO_INTERFACE_TYPE.to_string(),
                archetype_metadata: Some(Archetype_metadata::RpcMetadata(RpcMetadata {
                    method_mapping: vec![
                        RpcMethodMapping {
                            method_name: "SayHello".to_string(),
                            argument_message_name: "someip.rpc.HelloMessageRequest".to_string(),
                            return_message_name: "someip.rpc.HelloMessageResponse".to_string(),
                            ..Default::default()
                        },
                        RpcMethodMapping {
                            method_name: "Foo".to_string(),
                            argument_message_name: "google.protobuf.Empty".to_string(),
                            return_message_name: "google.protobuf.BoolValue".to_string(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                })),
                ..Default::default()
            }),]
        );
    }

    #[test]
    fn test_write_bytes_to_file_fails_for_directory() {
        // GIVEN
        let dir = tempdir().expect("Failed to create temp dir");
        let content = b"hello";

        // WHEN
        let step = GenerateVsidlConfig;
        let result = step.write_if_changed(content, dir.path());

        // THEN
        assert!(result.is_err());
    }

    #[test]
    fn test_generate_runtime_config_nonexistent_package() {
        // GIVEN
        let catalog = build_catalog();
        let (bundles, symbol_table) = form_bundles(&catalog);
        let package_name = "ThisPackageDoesNotExist";

        let filtered_bundles: Vec<_> =
            bundles.iter().filter(|b| b.package(&symbol_table) == package_name).cloned().collect();

        // WHEN
        let vsidl_config = GenerateVsidlConfig
            .generate_vsidl_runtime_config(&catalog, &symbol_table, &filtered_bundles, LEGACY_API)
            .unwrap();

        // THEN
        assert!(vsidl_config.unit_type_mapping.is_empty());
        assert!(vsidl_config.descriptor_mapping.is_empty());
    }

    #[test]
    fn test_action_generates_apex_and_vm_configs() {
        let catalog = build_catalog();
        let (_bundles, symbol_table) = form_bundles(&catalog);
        let dir = tempdir().expect("Failed to create temp dir");
        let output_path = dir.path().to_path_buf();

        // unused placeholders
        let c = tempdir().expect("Failed to create temp dir").into_path().display().to_string();
        let o = tempdir().expect("Failed to create temp dir").into_path().display().to_string();

        let cli = Cli {
            catalog_path: Some(PathBuf::from("catalog")),
            output_path: Some(output_path.clone()),
            target_api: LEGACY_API.to_string(),
            ..Cli::parse_from(["vsidlc", "-c", &c, "-o", &o])
        };

        let mut state = GeneratorToolState::new(
            symbol_table,
            catalog,
            cli,
            AndroidBpFileGroups { catalog: vec![], dependencies: vec![], upper_folder: vec![] },
        );

        let sb_name = "Manager";
        let mut sb_apex_data = ServiceBundleApexData {
            name: sb_name.to_string(),
            full_name: format!("{TIRE_PACKAGE}.{sb_name}"),
            ..Default::default()
        };
        sb_apex_data.resources.insert(
            "vsidl_schema".to_string(),
            ResourceData { filename: "vsidl-config.binpb".to_string(), ..Default::default() },
        );

        state.apex_data.push(ApexData {
            name: "test_apex".to_string(),
            service_bundles: vec![sb_apex_data],
            default_vm_name: "test_vm".to_string(),
            ..Default::default()
        });

        GenerateVsidlConfig.action(&mut state).expect("Action failed");

        // Verify SB-level config
        let sb_path =
            output_path.join(APEX_DIR).join("test_apex").join(sb_name).join("vsidl-config.binpb");
        assert_that!(sb_path.exists(), eq(true));

        // Verify APEX-level config
        let apex_path = output_path.join(APEX_DIR).join("test_apex").join("vsidl-config.binpb");
        assert_that!(apex_path.exists(), eq(true));

        // Verify VM-level config
        let vm_path = output_path.join(VM_DIR).join("test_vm").join("vsidl-config.binpb");
        assert_that!(vm_path.exists(), eq(true));
    }
}
