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

use crate::{
    SymbolCommon, SymbolId, SymbolTable, implement_ast_node_deref, implement_symbol_deref,
};
use crate::{proto_message_symbol::ProtoMessageSymbol, topic_symbol::TopicSymbol};
use serde::{Deserialize, Serialize};
use vsidl_v1::id_mapping::some_ip_to_sdv::Publisher as SomeIpPublisher;
use vsidl_v1::span::Span;

/// Symbol representing a SOME/IP publisher definition within the SOME/IP broker.
///
/// This struct holds information about a specific publisher declared in a `someip_to_sdv` block
/// including its AST node, common symbol properties, the publication it publishes.
/// It allows accessing the underlying [SomeIpPublisher] AST node via `Deref`.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct SomeIpPublisherSymbol {
    /// The original VSIDL AST node ([SomeIpPublisher]) this symbol was created from.
    #[serde(
        serialize_with = "vsidl_v1_common::serde_utils::serialize_proto",
        deserialize_with = "vsidl_v1_common::serde_utils::deserialize_proto"
    )]
    pub ast_node: SomeIpPublisher,
    /// Common information shared across all symbol types (like ID, name, scope).
    pub symbol: SymbolCommon,
    /// The number of messages the channel queue can hold.
    pub capacity: u32,
    /// Symbol ID of the [ProtoMessageSymbol] published by this publisher. Requires the symbol table to be linked.
    pub(crate) message: Option<SymbolId>,
    /// Symbol ID of the [ProtoMessageSymbol] used for translation by this publisher. Requires the symbol table to be linked.
    pub(crate) message_mapping: Option<SymbolId>,
    /// Symbol ID of the [TopicSymbol] this publisher publishes to. Requires the symbol table to be linked.
    pub(crate) topic: Option<SymbolId>,
}

// Implements Deref for the ast_node field, allowing direct access to the SomeIpPublisher fields.
implement_ast_node_deref!(SomeIpPublisherSymbol, SomeIpPublisher);

impl SomeIpPublisherSymbol {
    // This macro implements accessors for SymbolCommon, allowing access to its fields directly.
    implement_symbol_deref!();

    /// Returns the [ProtoMessageSymbol] associated with this publisher's message.
    ///
    /// # Parameters
    ///
    /// * `symbol_table` - The linked symbol table to resolve the message ID.
    ///
    /// # Returns
    ///
    /// The [ProtoMessageSymbol] that this publisher publishes.
    ///
    /// # Panics
    ///
    /// * If the symbol table is not linked.
    pub fn message<'a>(&self, symbol_table: &'a SymbolTable) -> &'a ProtoMessageSymbol {
        symbol_table.panic_if_not_linked();
        symbol_table.get_proto_message_symbol(&self.message.clone().unwrap()).unwrap()
    }

    /// Returns the [ProtoMessageSymbol] associated with this publisher's message mapping.
    ///
    /// # Parameters
    ///
    /// * `symbol_table` - The linked symbol table to resolve the message ID.
    ///
    /// # Returns
    ///
    /// The [ProtoMessageSymbol] that this publisher uses for message mapping.
    ///
    /// # Panics
    ///
    /// * If the symbol table is not linked.
    pub fn message_mapping<'a>(&self, symbol_table: &'a SymbolTable) -> &'a ProtoMessageSymbol {
        symbol_table.panic_if_not_linked();
        symbol_table.get_proto_message_symbol(&self.message_mapping.clone().unwrap()).unwrap()
    }

    /// Returns the [TopicSymbol] associated with this publisher.
    ///
    /// # Parameters
    ///
    /// * `symbol_table` - The linked symbol table to resolve the topic IDs.
    ///
    /// # Returns
    ///
    /// A `&TopicSymbol` representing the topic for this publisher.
    pub fn topic_symbol<'a>(&self, symbol_table: &'a SymbolTable) -> &'a TopicSymbol {
        symbol_table.panic_if_not_linked();
        symbol_table.get_topic_symbol(&self.topic.clone().unwrap()).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symbol_table_creator::SymbolTableCreator;
    use crate::symbol_table_linker::SymbolTableLinker;
    use vsidl_v1::id_mapping::SomeIpToSdv;
    use vsidl_v1::id_mapping::some_ip_to_sdv::{EventMapping, Publisher};
    use vsidl_v1_common::{AstNode, Catalog};

    fn setup_test() -> (SymbolTable, SomeIpPublisherSymbol) {
        let mut catalog = Catalog::new();
        catalog.proto_descriptors.extend([vsidl_v1_test_data::DESCRIPTOR_MESSAGE_PROTO.clone()]);

        let mut vsidl_entry = vsidl_v1_test_data::VSIDL_BUNDLE_ONE_VALID.clone();

        let mut publisher = Publisher::new();
        publisher.message = "Pressure".to_string();
        publisher.topic = "one".to_string();
        publisher.capacity = 10;
        publisher.message_mapping = Some("sdv.test.Pressure".to_string());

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
        let publisher_symbol = symbol_table.get_all_someip_publisher_symbols()[0].clone();
        (symbol_table, publisher_symbol)
    }

    #[test]
    fn test_someip_publisher_symbol() {
        let (symbol_table, publisher) = setup_test();
        assert_eq!(publisher.capacity, 10);
        assert_eq!(publisher.ast_node.message, "Pressure");
        assert_eq!(publisher.ast_node.topic, "one");

        let message = publisher.message(&symbol_table);
        assert_eq!(message.full_name(&symbol_table), "sdv.test.Pressure");

        let message_mapping = publisher.message_mapping(&symbol_table);
        assert_eq!(message_mapping.full_name(&symbol_table), "sdv.test.Pressure");

        let topic = publisher.topic_symbol(&symbol_table);
        assert_eq!(topic.name(), "one");
    }

    #[test]
    fn test_someip_publisher_symbol_implicit_message_mapping() {
        let mut catalog = Catalog::new();
        catalog.proto_descriptors.extend([vsidl_v1_test_data::DESCRIPTOR_MESSAGE_PROTO.clone()]);

        let mut vsidl_entry = vsidl_v1_test_data::VSIDL_BUNDLE_ONE_VALID.clone();

        let mut publisher = Publisher::new();
        publisher.message = "Pressure".to_string();
        publisher.topic = "one".to_string();
        publisher.capacity = 10;
        publisher.message_mapping = None;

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
        let symbol_table = linker.symbol_table();
        let publisher = &symbol_table.get_all_someip_publisher_symbols()[0];

        let message = publisher.message(symbol_table);
        assert_eq!(message.full_name(symbol_table), "sdv.test.Pressure");

        let message_mapping = publisher.message_mapping(symbol_table);
        assert_eq!(message_mapping.full_name(symbol_table), "sdv.test.Pressure");
    }
}
