/*
 * Copyright (C) 2026 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

//! Context condition checking that SOME/IP message mapping options and field configurations are valid.

use crate::{FindingCollector, FindingId, impl_context_condition_symtab};
use protobuf::Message;
use protobuf::UnknownValueRef;
use protobuf::descriptor::FieldDescriptorProto;
use protobuf::descriptor::field_descriptor_proto::{Label, Type};
use std::collections::HashMap;
use vsidl_v1::broker_config::LengthFieldSize;
use vsidl_v1::type_mapping::{
    ArrayConfig, NumericType, StringConfig, StructFieldConfig, StructMessageConfig,
};
use vsidl_v1_common::VsidlVisitor;
use vsidl_v1_symbols::proto_message_symbol::ProtoMessageSymbol;
use vsidl_v1_symbols::{
    SymbolTable, SymbolTableChecker, someip_client_symbol::SomeIpRpcClientSymbol,
    someip_publisher_symbol::SomeIpPublisherSymbol, someip_server_symbol::SomeIpRpcServerSymbol,
    someip_subscriber_symbol::SomeIpSubscriberSymbol,
};

/// Validates that SOME/IP message mapping options and field configurations are valid.
#[derive(Default)]
pub struct SomeIpInvalidMessageMapping {
    finding_collector: FindingCollector,
}
impl_context_condition_symtab!(SomeIpInvalidMessageMapping);
impl VsidlVisitor for SomeIpInvalidMessageMapping {}

impl SymbolTableChecker for SomeIpInvalidMessageMapping {
    fn check_someip_publisher(
        &mut self,
        symbol_table: &SymbolTable,
        publisher: &SomeIpPublisherSymbol,
    ) {
        let message_mapping = publisher.message_mapping(symbol_table);
        self.validate_message(message_mapping, symbol_table);
    }

    fn check_someip_subscriber(
        &mut self,
        symbol_table: &SymbolTable,
        subscriber: &SomeIpSubscriberSymbol,
    ) {
        let message_mapping = subscriber.message_mapping(symbol_table);
        self.validate_message(message_mapping, symbol_table);
    }

    fn check_someip_client(&mut self, symbol_table: &SymbolTable, client: &SomeIpRpcClientSymbol) {
        let method_message_mappings = client.method_message_mappings(symbol_table);
        for (_, (input_type, output_type)) in method_message_mappings {
            self.validate_message(input_type, symbol_table);
            self.validate_message(output_type, symbol_table);
        }
    }

    fn check_someip_server(&mut self, symbol_table: &SymbolTable, server: &SomeIpRpcServerSymbol) {
        let method_message_mappings = server.method_message_mappings(symbol_table);
        for (_, (input_type, output_type)) in method_message_mappings {
            self.validate_message(input_type, symbol_table);
            self.validate_message(output_type, symbol_table);
        }
    }
}

impl SomeIpInvalidMessageMapping {
    fn validate_message(
        &mut self,
        proto_message_symbol: &ProtoMessageSymbol,
        symbol_table: &SymbolTable,
    ) {
        let descriptor_proto = &proto_message_symbol.ast_node;
        let message_fields: HashMap<u32, FieldDescriptorProto> = descriptor_proto
            .field
            .iter()
            .map(|field| (field.number() as u32, field.clone()))
            .collect();
        const STRUCT_MESSAGE_CONFIG_OPTION: u32 = 50300;
        if let Some(message_options) = descriptor_proto.options.as_ref() {
            if let Some(raw_value) =
                message_options.special_fields.unknown_fields().get(STRUCT_MESSAGE_CONFIG_OPTION)
            {
                let UnknownValueRef::LengthDelimited(config_bytes) = raw_value else {
                    panic!("Error parsing StructMessageConfig option");
                };
                let message_config = StructMessageConfig::parse_from_bytes(config_bytes).unwrap();
                for field_number in &message_config.field_numbers {
                    if !message_fields.contains_key(field_number) {
                        self.finding_collector.error(
                            FindingId::SomeIpInvalidMessageMapping,
                            format!(
                                "Message '{}' StructMessageConfig option references non-existent field number {}.",
                                descriptor_proto.name(),
                                field_number
                            ),
                            format!("Non-existent field number {}", field_number).into(),
                            vec![proto_message_symbol.span()],
                        );
                    }
                }
                let used_fields = if message_config.field_numbers.is_empty() {
                    message_fields.keys().copied().collect()
                } else {
                    message_config.field_numbers.clone()
                };
                for field in used_fields {
                    if let Some(field_descriptor) = message_fields.get(&field) {
                        self.validate_field(proto_message_symbol, field_descriptor, symbol_table);
                    }
                }
            }
        } else {
            for field in message_fields.keys() {
                self.validate_field(
                    proto_message_symbol,
                    message_fields.get(field).unwrap(),
                    symbol_table,
                );
            }
        }
    }

    fn validate_field(
        &mut self,
        proto_message_symbol: &ProtoMessageSymbol,
        field_descriptor_proto: &FieldDescriptorProto,
        symbol_table: &SymbolTable,
    ) {
        let descriptor_proto = &proto_message_symbol.ast_node;
        const ARRAY_CONFIG_FIELD_OPTION: u32 = 50302;
        let array_config_option =
            field_descriptor_proto.special_fields.unknown_fields().get(ARRAY_CONFIG_FIELD_OPTION);
        if let Some(raw_value) = array_config_option {
            let UnknownValueRef::LengthDelimited(config_bytes) = raw_value else {
                panic!("Error parsing ArrayConfig option");
            };
            if field_descriptor_proto.label() != Label::LABEL_REPEATED
                && field_descriptor_proto.type_() != Type::TYPE_BYTES
            {
                self.finding_collector.error(
                    FindingId::SomeIpInvalidMessageMapping,
                    format!(
                        "Field '{}' in message '{}' has ArrayConfig option but is not a repeated or bytes field.",
                        field_descriptor_proto.name(),
                        descriptor_proto.name()
                    ),
                    "ArrayConfig specified on non-array field".to_string().into(),
                    vec![proto_message_symbol.span()],
                );
            }
            let array_config = ArrayConfig::parse_from_bytes(config_bytes).unwrap();
            if array_config.len_field_size() == LengthFieldSize::FIELD_SIZE_ZERO_BYTES {
                self.finding_collector.error(
                    FindingId::SomeIpInvalidMessageMapping,
                    format!(
                        "Field '{}' in message '{}' has ArrayConfig with invalid len_field_size zero bytes.",
                        field_descriptor_proto.name(),
                        descriptor_proto.name()
                    ),
                    format!("Invalid len_field_size for field '{}': Must be non-zero", field_descriptor_proto.name()).into(),
                    vec![proto_message_symbol.span()],
                );
            }
        }
        const STRING_CONFIG_FIELD_OPTION: u32 = 50301;
        let string_config_option =
            field_descriptor_proto.special_fields.unknown_fields().get(STRING_CONFIG_FIELD_OPTION);
        if let Some(raw_value) = string_config_option {
            let UnknownValueRef::LengthDelimited(config_bytes) = raw_value else {
                panic!("Error parsing StringConfig option");
            };
            if field_descriptor_proto.type_() != Type::TYPE_STRING {
                self.finding_collector.error(
                    FindingId::SomeIpInvalidMessageMapping,
                    format!(
                        "Field '{}' in message '{}' has StringConfig option but is not a string field.",
                        field_descriptor_proto.name(),
                        descriptor_proto.name()
                    ),
                    "StringConfig specified on non-string field".to_string().into(),
                    vec![proto_message_symbol.span()],
                );
            }
            let string_config = StringConfig::parse_from_bytes(config_bytes).unwrap();
            if string_config.len_field_size() == LengthFieldSize::FIELD_SIZE_ZERO_BYTES {
                self.finding_collector.error(
                    FindingId::SomeIpInvalidMessageMapping,
                    format!(
                        "Field '{}' in message '{}' has StringConfig with invalid len_field_size zero bytes.",
                        field_descriptor_proto.name(),
                        descriptor_proto.name()
                    ),
                    format!("Invalid len_field_size for field '{}': Must be non-zero", field_descriptor_proto.name()).into(),
                    vec![proto_message_symbol.span()],
                );
            }
        }
        const STRUCT_CONFIG_FIELD_OPTION: u32 = 50303;
        let struct_field_config =
            field_descriptor_proto.special_fields.unknown_fields().get(STRUCT_CONFIG_FIELD_OPTION);
        if let Some(raw_value) = struct_field_config {
            let UnknownValueRef::LengthDelimited(config_bytes) = raw_value else {
                panic!("Error parsing StructFieldConfig option");
            };
            if field_descriptor_proto.type_() != Type::TYPE_MESSAGE {
                self.finding_collector.error(
                    FindingId::SomeIpInvalidMessageMapping,
                    format!(
                        "Field '{}' in message '{}' has StructFieldConfig option but is not a message field.",
                        field_descriptor_proto.name(),
                        descriptor_proto.name()
                    ),
                    "StructFieldConfig specified on non-message field".to_string().into(),
                    vec![proto_message_symbol.span()],
                );
            }
            let struct_config = StructFieldConfig::parse_from_bytes(config_bytes).unwrap();
            let nested_proto_symbols = if let Some(message_mapping) = struct_config.message_mapping
            {
                symbol_table.resolve_proto_message_fqn(message_mapping)
            } else {
                symbol_table.resolve_proto_message_fqn(field_descriptor_proto.type_name())
            };
            if let Some(nested_proto_symbol) = nested_proto_symbols.first() {
                self.validate_message(nested_proto_symbol, symbol_table);
            }
        } else if field_descriptor_proto.type_() == Type::TYPE_MESSAGE {
            if let Some(nested_proto_symbol) =
                symbol_table.resolve_proto_message_fqn(field_descriptor_proto.type_name()).first()
            {
                self.validate_message(nested_proto_symbol, symbol_table);
            }
        }
        const NUMERIC_TYPE_FIELD_OPTION: u32 = 50300;
        let numeric_type_option =
            field_descriptor_proto.special_fields.unknown_fields().get(NUMERIC_TYPE_FIELD_OPTION);
        if let Some(raw_value) = numeric_type_option {
            let UnknownValueRef::Varint(value) = raw_value else {
                panic!("Error parsing NumericType option");
            };
            self.validate_numeric_option(proto_message_symbol, field_descriptor_proto, value);
        }
    }

    fn validate_numeric_option(
        &mut self,
        proto_message_symbol: &ProtoMessageSymbol,
        field_descriptor_proto: &FieldDescriptorProto,
        value: u64,
    ) {
        let descriptor_proto = &proto_message_symbol.ast_node;
        let numeric_type = match value {
            1 => NumericType::NUMERIC_INT8,
            2 => NumericType::NUMERIC_INT16,
            3 => NumericType::NUMERIC_INT32,
            4 => NumericType::NUMERIC_INT64,
            5 => NumericType::NUMERIC_UINT8,
            6 => NumericType::NUMERIC_UINT16,
            7 => NumericType::NUMERIC_UINT32,
            8 => NumericType::NUMERIC_UINT64,
            9 => NumericType::NUMERIC_FLOAT32,
            10 => NumericType::NUMERIC_FLOAT64,
            _ => {
                self.finding_collector.error(
                    FindingId::SomeIpInvalidMessageMapping,
                    format!(
                        "Field '{}' in message '{}' has invalid numeric type option value {}.",
                        field_descriptor_proto.name(),
                        descriptor_proto.name(),
                        value
                    ),
                    format!(
                        "Invalid numeric type option specified on field '{}'",
                        field_descriptor_proto.name()
                    )
                    .into(),
                    vec![proto_message_symbol.span()],
                );
                return;
            }
        };
        let field_type = field_descriptor_proto.type_();
        let is_valid = match field_type {
            Type::TYPE_DOUBLE => numeric_type == NumericType::NUMERIC_FLOAT64,
            Type::TYPE_FLOAT => {
                numeric_type == NumericType::NUMERIC_FLOAT64
                    || numeric_type == NumericType::NUMERIC_FLOAT32
            }
            Type::TYPE_UINT32 | Type::TYPE_FIXED32 => {
                numeric_type == NumericType::NUMERIC_UINT8
                    || numeric_type == NumericType::NUMERIC_UINT16
                    || numeric_type == NumericType::NUMERIC_UINT32
            }
            Type::TYPE_INT32 | Type::TYPE_SINT32 | Type::TYPE_SFIXED32 => {
                numeric_type == NumericType::NUMERIC_INT8
                    || numeric_type == NumericType::NUMERIC_INT16
                    || numeric_type == NumericType::NUMERIC_INT32
            }
            Type::TYPE_ENUM => {
                numeric_type == NumericType::NUMERIC_UINT8
                    || numeric_type == NumericType::NUMERIC_UINT16
                    || numeric_type == NumericType::NUMERIC_INT8
                    || numeric_type == NumericType::NUMERIC_INT16
                    || numeric_type == NumericType::NUMERIC_INT32
            }
            Type::TYPE_UINT64 | Type::TYPE_FIXED64 => {
                numeric_type == NumericType::NUMERIC_UINT8
                    || numeric_type == NumericType::NUMERIC_UINT16
                    || numeric_type == NumericType::NUMERIC_UINT32
                    || numeric_type == NumericType::NUMERIC_UINT64
            }
            Type::TYPE_INT64 | Type::TYPE_SINT64 | Type::TYPE_SFIXED64 => {
                numeric_type == NumericType::NUMERIC_INT8
                    || numeric_type == NumericType::NUMERIC_INT16
                    || numeric_type == NumericType::NUMERIC_INT32
                    || numeric_type == NumericType::NUMERIC_INT64
            }
            _ => false,
        };
        if !is_valid {
            self.finding_collector.error(
                FindingId::SomeIpInvalidMessageMapping,
                format!(
                    "Field '{}' in message '{}' of type {:?} has incompatible numeric type option {:?}.",
                    field_descriptor_proto.name(),
                    descriptor_proto.name(),
                    field_type,
                    numeric_type
                ),
                format!(
                    "Invalid numeric type option specified on field '{}'",
                    field_descriptor_proto.name()
                )
                .into(),
                vec![proto_message_symbol.span()],
            );
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::context_condition::ContextCondition;
    use protobuf::descriptor::DescriptorProto;
    use protobuf::descriptor::FieldDescriptorProto;
    use protobuf::descriptor::FileDescriptorProto;
    use vsidl_v1::id_mapping::SomeIpToSdv;
    use vsidl_v1::id_mapping::some_ip_to_sdv::{EventMapping, Publisher};
    use vsidl_v1_common::{AstNode, Catalog, ProtoBuildTargetMetadata};
    use vsidl_v1_symbols::{SymbolTable, SymbolTableCreator, SymbolTableLinker};

    fn create_symbol_table_for_proto_msg(
        msg: DescriptorProto,
    ) -> (SymbolTable, ProtoMessageSymbol) {
        let mut catalog = Catalog::new();
        let mut file_desc = FileDescriptorProto::new();
        file_desc.set_name("test.proto".to_string());
        file_desc.set_package("sdv.test".to_string());
        let msg_name = msg.name().to_string();
        file_desc.message_type.push(msg);

        let metadata = ProtoBuildTargetMetadata {
            folder: std::path::PathBuf::new(),
            target_name: Some("test_target".to_string()),
            crate_name: Some("test_crate".to_string()),
        };
        catalog.proto_descriptors.push((metadata, file_desc));

        let mut vsidl_entry = vsidl_v1_test_data::VSIDL_BUNDLE_ONE_VALID.clone();

        let mut publisher = Publisher::new();
        publisher.message = format!("sdv.test.{}", msg_name);
        publisher.topic = "one".to_string();
        publisher.capacity = 10;

        let mut event_mapping = EventMapping::new();
        event_mapping.publisher = protobuf::MessageField::some(publisher);

        let mut someip_to_sdv = SomeIpToSdv::new();
        someip_to_sdv.service_id = 0x1000;
        someip_to_sdv.instance_id = 1;
        someip_to_sdv.event.push(event_mapping);

        vsidl_entry.1.someip_to_sdv.push(someip_to_sdv);
        catalog.catalog_vsidl_files.push(vsidl_entry);

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();
        let symbol_table = linker.symbol_table().clone();
        let symbol =
            symbol_table.resolve_proto_message_fqn(format!("sdv.test.{}", msg_name))[0].clone();
        (symbol_table, symbol)
    }

    #[test]
    fn test_valid_message_mapping() {
        let mut checker = SomeIpInvalidMessageMapping::default();
        let mut descriptor = DescriptorProto::new();
        descriptor.set_name("ValidMsg".to_string());
        let (symbol_table, proto_message_symbol) = create_symbol_table_for_proto_msg(descriptor);
        checker.validate_message(&proto_message_symbol, &symbol_table);
        assert!(checker.finding_collector.findings().is_empty());
    }

    #[test]
    fn test_array_config_on_non_repeated_field() {
        let mut checker = SomeIpInvalidMessageMapping::default();

        let mut descriptor = DescriptorProto::new();
        descriptor.set_name("TestMsg".to_string());

        let mut field = FieldDescriptorProto::new();
        field.set_name("field1".to_string());
        field.set_number(1);
        field.set_label(Label::LABEL_OPTIONAL);
        field.set_type(Type::TYPE_INT32);

        let mut config = ArrayConfig::new();
        config.set_len_field_size(LengthFieldSize::FIELD_SIZE_TWO_BYTES);
        let config_bytes = config.write_to_bytes().unwrap();
        field.mut_special_fields().mut_unknown_fields().add_length_delimited(50302, config_bytes);

        descriptor.field.push(field);
        let (symbol_table, proto_message_symbol) = create_symbol_table_for_proto_msg(descriptor);
        checker.validate_message(&proto_message_symbol, &symbol_table);

        assert!(!checker.finding_collector.findings().is_empty());
        assert_eq!(checker.finding_collector.findings().len(), 1);
        assert_eq!(
            checker.finding_collector.findings()[0].id,
            FindingId::SomeIpInvalidMessageMapping
        );
    }

    #[test]
    fn test_string_config_on_non_string_field() {
        let mut checker = SomeIpInvalidMessageMapping::default();

        let mut descriptor = DescriptorProto::new();
        descriptor.set_name("TestMsgStr".to_string());

        let mut field = FieldDescriptorProto::new();
        field.set_name("field1".to_string());
        field.set_number(1);
        field.set_type(Type::TYPE_INT32);

        let mut config = StringConfig::new();
        config.set_len_field_size(LengthFieldSize::FIELD_SIZE_TWO_BYTES);
        let config_bytes = config.write_to_bytes().unwrap();
        field.mut_special_fields().mut_unknown_fields().add_length_delimited(50301, config_bytes);

        descriptor.field.push(field);
        let (symbol_table, proto_message_symbol) = create_symbol_table_for_proto_msg(descriptor);
        checker.validate_message(&proto_message_symbol, &symbol_table);

        assert!(!checker.finding_collector.findings().is_empty());
    }

    #[test]
    fn test_invalid_numeric_option() {
        let mut checker = SomeIpInvalidMessageMapping::default();

        let mut descriptor = DescriptorProto::new();
        descriptor.set_name("TestMsgNum".to_string());

        let mut field = FieldDescriptorProto::new();
        field.set_name("field1".to_string());
        field.set_number(1);
        field.set_type(Type::TYPE_STRING);

        descriptor.field.push(field);
        let (_symbol_table, proto_message_symbol) = create_symbol_table_for_proto_msg(descriptor);
        let field_desc = &proto_message_symbol.ast_node.field[0];
        checker.validate_numeric_option(&proto_message_symbol, field_desc, 1);

        assert!(!checker.finding_collector.findings().is_empty());
    }

    #[test]
    fn test_valid_symbol_table_validation() {
        let mut catalog = Catalog::new();
        catalog.proto_descriptors.extend([
            vsidl_v1_test_data::DESCRIPTOR_MESSAGE_PROTO.clone(),
            vsidl_v1_test_data::DESCRIPTOR_PLACEHOLDER_RPC_PROTO.clone(),
        ]);
        catalog.catalog_vsidl_files.push(vsidl_v1_test_data::VSIDL_BUNDLE_ONE_VALID.clone());

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut checker = SomeIpInvalidMessageMapping::default();
        checker.check_symbol_table(linker.symbol_table());
        assert!(checker.finding_collector.findings().is_empty());
    }

    #[test]
    fn test_nested_message_validation_with_symbol_table() {
        let mut catalog = Catalog::new();

        let mut file_desc = FileDescriptorProto::new();
        file_desc.set_name("nested_test.proto".to_string());
        file_desc.set_package("sdv.test".to_string());

        let mut child_msg = DescriptorProto::new();
        child_msg.set_name("ChildMsg".to_string());

        let mut child_field = FieldDescriptorProto::new();
        child_field.set_name("child_field".to_string());
        child_field.set_number(1);
        child_field.set_label(Label::LABEL_OPTIONAL);
        child_field.set_type(Type::TYPE_INT32);

        let mut config = ArrayConfig::new();
        config.set_len_field_size(LengthFieldSize::FIELD_SIZE_TWO_BYTES);
        let config_bytes = config.write_to_bytes().unwrap();
        child_field
            .mut_special_fields()
            .mut_unknown_fields()
            .add_length_delimited(50302, config_bytes);
        child_msg.field.push(child_field);

        let mut parent_msg = DescriptorProto::new();
        parent_msg.set_name("ParentMsg".to_string());

        let mut parent_field = FieldDescriptorProto::new();
        parent_field.set_name("nested".to_string());
        parent_field.set_number(1);
        parent_field.set_type(Type::TYPE_MESSAGE);
        parent_field.set_type_name("sdv.test.ChildMsg".to_string());
        parent_msg.field.push(parent_field);

        file_desc.message_type.push(child_msg);
        file_desc.message_type.push(parent_msg);
        let metadata = ProtoBuildTargetMetadata {
            folder: std::path::PathBuf::new(),
            target_name: Some("test_target".to_string()),
            crate_name: Some("test_crate".to_string()),
        };
        catalog.proto_descriptors.push((metadata, file_desc));

        let mut vsidl_entry = vsidl_v1_test_data::VSIDL_BUNDLE_ONE_VALID.clone();

        let mut publisher = Publisher::new();
        publisher.message = "sdv.test.ParentMsg".to_string();
        publisher.topic = "one".to_string();
        publisher.capacity = 10;

        let mut event_mapping = EventMapping::new();
        event_mapping.publisher = protobuf::MessageField::some(publisher);

        let mut someip_to_sdv = SomeIpToSdv::new();
        someip_to_sdv.service_id = 0x1000;
        someip_to_sdv.instance_id = 1;
        someip_to_sdv.event.push(event_mapping);

        vsidl_entry.1.someip_to_sdv.push(someip_to_sdv);
        catalog.catalog_vsidl_files.push(vsidl_entry);

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut checker = SomeIpInvalidMessageMapping::default();
        checker.check_symbol_table(linker.symbol_table());

        assert!(!checker.finding_collector.findings().is_empty());
        assert_eq!(
            checker.finding_collector.findings()[0].id,
            FindingId::SomeIpInvalidMessageMapping
        );
    }

    #[test]
    fn test_nested_message_with_struct_field_config_with_symbol_table() {
        let mut catalog = Catalog::new();

        let mut file_desc = FileDescriptorProto::new();
        file_desc.set_name("struct_config_test.proto".to_string());
        file_desc.set_package("sdv.test".to_string());

        let mut target_msg = DescriptorProto::new();
        target_msg.set_name("TargetMsg".to_string());

        let mut target_field = FieldDescriptorProto::new();
        target_field.set_name("bad_string_field".to_string());
        target_field.set_number(1);
        target_field.set_type(Type::TYPE_INT32);

        let mut str_config = StringConfig::new();
        str_config.set_len_field_size(LengthFieldSize::FIELD_SIZE_TWO_BYTES);
        let str_config_bytes = str_config.write_to_bytes().unwrap();
        target_field
            .mut_special_fields()
            .mut_unknown_fields()
            .add_length_delimited(50301, str_config_bytes);
        target_msg.field.push(target_field);

        let mut parent_msg = DescriptorProto::new();
        parent_msg.set_name("ParentMsg2".to_string());

        let mut parent_field = FieldDescriptorProto::new();
        parent_field.set_name("struct_field".to_string());
        parent_field.set_number(1);
        parent_field.set_type(Type::TYPE_MESSAGE);
        parent_field.set_type_name("sdv.test.DummyMsg".to_string());

        let mut struct_config = StructFieldConfig::new();
        struct_config.message_mapping = Some("sdv.test.TargetMsg".to_string());
        let struct_config_bytes = struct_config.write_to_bytes().unwrap();
        parent_field
            .mut_special_fields()
            .mut_unknown_fields()
            .add_length_delimited(50303, struct_config_bytes);
        parent_msg.field.push(parent_field);

        file_desc.message_type.push(target_msg);
        file_desc.message_type.push(parent_msg);
        let metadata2 = ProtoBuildTargetMetadata {
            folder: std::path::PathBuf::new(),
            target_name: Some("test_target".to_string()),
            crate_name: Some("test_crate".to_string()),
        };
        catalog.proto_descriptors.push((metadata2, file_desc));

        let mut vsidl_entry = vsidl_v1_test_data::VSIDL_BUNDLE_ONE_VALID.clone();

        let mut publisher = Publisher::new();
        publisher.message = "sdv.test.ParentMsg2".to_string();
        publisher.topic = "one".to_string();
        publisher.capacity = 10;

        let mut event_mapping = EventMapping::new();
        event_mapping.publisher = protobuf::MessageField::some(publisher);

        let mut someip_to_sdv = SomeIpToSdv::new();
        someip_to_sdv.service_id = 0x1000;
        someip_to_sdv.instance_id = 1;
        someip_to_sdv.event.push(event_mapping);

        vsidl_entry.1.someip_to_sdv.push(someip_to_sdv);
        catalog.catalog_vsidl_files.push(vsidl_entry);

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut checker = SomeIpInvalidMessageMapping::default();
        checker.check_symbol_table(linker.symbol_table());

        assert!(!checker.finding_collector.findings().is_empty());
        assert_eq!(
            checker.finding_collector.findings()[0].id,
            FindingId::SomeIpInvalidMessageMapping
        );
    }
}
