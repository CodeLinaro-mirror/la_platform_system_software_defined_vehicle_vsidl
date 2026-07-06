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
use crate::{
    proto_message_symbol::ProtoMessageSymbol, proto_rpc_service_symbol::ProtoRpcServiceSymbol,
    rpc_channel_symbol::RpcChannelSymbol,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use vsidl_v1::id_mapping::sdv_to_some_ip::ChannelToSomeIpMapping;
use vsidl_v1::span::Span;

/// Symbol representing a RPC client definition within the SOME/IP broker.
///
/// This struct holds information about a specific RPC client declared in a `sdv_to_someip` block
/// including its AST node, common symbol properties, the service it consumes.
/// It allows accessing the underlying [ChannelToSomeIpMapping] AST node via `Deref`.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct SomeIpRpcClientSymbol {
    /// The original VSIDL AST node ([ChannelToSomeIpMapping]) this symbol was created from.
    #[serde(
        serialize_with = "vsidl_v1_common::serde_utils::serialize_proto",
        deserialize_with = "vsidl_v1_common::serde_utils::deserialize_proto"
    )]
    pub ast_node: ChannelToSomeIpMapping,
    /// Common information shared across all symbol types (like ID, name, scope).
    pub symbol: SymbolCommon,
    /// The message mappings for the methods associated with the SOME/IP client. This is a map from method name
    /// to a pair of [SymbolId]s representing the request and response message that should be used for translation
    /// by the SOME/IP broker. Note that these may be different from the actual messages defined the proto service
    /// methods.
    pub(crate) method_message_mappings: HashMap<String, (SymbolId, SymbolId)>,
    /// Symbol ID of the [ProtoRpcServiceSymbol] consumed by this client. Requires the symbol table to be linked.
    pub(crate) requested_service: Option<SymbolId>,
    /// Symbol ID of the [RpcChannelSymbol] used by this client. Requires the symbol table to be linked.
    pub(crate) channel: Option<SymbolId>,
}

// Implements Deref for the ast_node field, allowing direct access to the 'ChannelToSomeIpMapping' fields.
implement_ast_node_deref!(SomeIpRpcClientSymbol, ChannelToSomeIpMapping);

impl SomeIpRpcClientSymbol {
    // This macro implements accessors for SymbolCommon, allowing access to its fields directly.
    implement_symbol_deref!();

    /// Returns the [ProtoMessageSymbol]s associated with this client's mapped methods.
    ///
    /// # Parameters
    ///
    /// * `symbol_table` - The linked symbol table to resolve the message ID.
    ///
    /// # Returns
    ///
    /// The [ProtoMessageSymbol] that this subscriber uses for message mapping.
    ///
    /// # Panics
    ///
    /// * If the symbol table is not linked.
    pub fn method_message_mappings<'a>(
        &self,
        symbol_table: &'a SymbolTable,
    ) -> HashMap<String, (&'a ProtoMessageSymbol, &'a ProtoMessageSymbol)> {
        symbol_table.panic_if_not_linked();
        let mut map = HashMap::new();
        for (method, (input_symbol, output_symbol)) in self.method_message_mappings.iter() {
            let input_type = symbol_table.get_proto_message_symbol(input_symbol).unwrap();
            let output_type = symbol_table.get_proto_message_symbol(output_symbol).unwrap();
            map.insert(method.clone(), (input_type, output_type));
        }
        map
    }

    /// Returns the [ProtoRpcServiceSymbol] associated with this client.
    ///
    /// # Parameters
    ///
    /// * `symbol_table` - The linked symbol table to resolve the service ID.
    ///
    /// # Returns
    ///
    /// The [ProtoRpcServiceSymbol] that this client consumes.
    ///
    /// # Panics
    ///
    /// * If the symbol table is not linked.
    pub fn service<'a>(&self, symbol_table: &'a SymbolTable) -> &'a ProtoRpcServiceSymbol {
        symbol_table.panic_if_not_linked();
        symbol_table.get_proto_rpc_service_symbol(&self.requested_service.clone().unwrap()).unwrap()
    }

    /// Returns the [RpcChannelSymbol] associated with this client.
    ///
    /// # Parameters
    ///
    /// * `symbol_table` - The linked symbol table to resolve the channel ID.
    ///
    /// # Returns
    ///
    /// The [RpcChannelSymbol] that this client uses.
    ///
    /// # Panics
    ///
    /// * If the symbol table is not linked.
    pub fn channel<'a>(&self, symbol_table: &'a SymbolTable) -> &'a RpcChannelSymbol {
        symbol_table.panic_if_not_linked();
        assert!(!symbol_table.uses_pdk29());
        symbol_table.get_rpc_channel_symbol(&self.channel.clone().unwrap()).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symbol_table_creator::SymbolTableCreator;
    use crate::symbol_table_linker::SymbolTableLinker;
    use vsidl_v1::id_mapping::sdv_to_some_ip::ChannelToSomeIpMapping;
    use vsidl_v1::id_mapping::{MethodMapping, SdvToSomeIp};
    use vsidl_v1_common::{AstNode, Catalog};

    fn setup_test() -> (SymbolTable, SomeIpRpcClientSymbol) {
        let mut catalog = Catalog::new();
        catalog.proto_descriptors.extend([
            vsidl_v1_test_data::DESCRIPTOR_MESSAGE_PROTO.clone(),
            vsidl_v1_test_data::DESCRIPTOR_PLACEHOLDER_RPC_PROTO.clone(),
        ]);

        let mut vsidl_entry = vsidl_v1_test_data::VSIDL_BUNDLE_ONE_VALID.clone();

        let mut channel_mapping = ChannelToSomeIpMapping::new();
        channel_mapping.service = "sdv.test.PlaceholderRpc".to_string();
        channel_mapping.channel = "ONE".to_string();
        let mut client_method_mapping = MethodMapping::new();
        client_method_mapping.name = "my_rpc".to_string();
        client_method_mapping.service_arg_mapping = Some("sdv.test.PlaceholderRequest".to_string());
        client_method_mapping.service_return_mapping =
            Some("sdv.test.PlaceholderResponse".to_string());
        channel_mapping.method.push(client_method_mapping);

        let mut sdv_to_someip = SdvToSomeIp::new();
        sdv_to_someip.client.push(channel_mapping);
        vsidl_entry.1.sdv_to_someip.push(sdv_to_someip);

        catalog.catalog_vsidl_files.push(vsidl_entry);

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();
        let symbol_table = linker.symbol_table().clone();
        let client_symbol = symbol_table.get_all_someip_client_symbols()[0].clone();
        (symbol_table, client_symbol)
    }

    #[test]
    fn test_someip_client_symbol() {
        let (symbol_table, client) = setup_test();
        assert_eq!(client.ast_node.service, "sdv.test.PlaceholderRpc");
        assert_eq!(client.ast_node.channel, "ONE");

        let service = client.service(&symbol_table);
        assert_eq!(service.full_name(&symbol_table), "sdv.test.PlaceholderRpc");

        if !symbol_table.uses_pdk29() {
            let channel = client.channel(&symbol_table);
            assert_eq!(channel.name(), "ONE");
        }

        let mappings = client.method_message_mappings(&symbol_table);
        assert_eq!(mappings.len(), 1);
        let (input, output) = mappings.get("my_rpc").unwrap();
        assert_eq!(input.full_name(&symbol_table), "sdv.test.PlaceholderRequest");
        assert_eq!(output.full_name(&symbol_table), "sdv.test.PlaceholderResponse");
    }

    #[test]
    fn test_someip_client_symbol_implicit_message_mapping() {
        let mut catalog = Catalog::new();
        catalog.proto_descriptors.extend([
            vsidl_v1_test_data::DESCRIPTOR_MESSAGE_PROTO.clone(),
            vsidl_v1_test_data::DESCRIPTOR_PLACEHOLDER_RPC_PROTO.clone(),
        ]);

        let mut vsidl_entry = vsidl_v1_test_data::VSIDL_BUNDLE_ONE_VALID.clone();

        let mut channel_mapping = ChannelToSomeIpMapping::new();
        channel_mapping.service = "sdv.test.PlaceholderRpc".to_string();
        channel_mapping.channel = "ONE".to_string();
        let mut client_method_mapping = MethodMapping::new();
        client_method_mapping.name = "my_rpc".to_string();
        client_method_mapping.service_arg_mapping = None;
        client_method_mapping.service_return_mapping = None;
        channel_mapping.method.push(client_method_mapping);

        let mut sdv_to_someip = SdvToSomeIp::new();
        sdv_to_someip.client.push(channel_mapping);
        vsidl_entry.1.sdv_to_someip.push(sdv_to_someip);

        catalog.catalog_vsidl_files.push(vsidl_entry);

        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();
        let symbol_table = linker.symbol_table();
        let client = &symbol_table.get_all_someip_client_symbols()[0];

        let mappings = client.method_message_mappings(symbol_table);
        assert_eq!(mappings.len(), 1);
        let (input, output) = mappings.get("my_rpc").unwrap();
        assert_eq!(input.full_name(symbol_table), "sdv.test.PlaceholderRequest");
        assert_eq!(output.full_name(symbol_table), "sdv.test.PlaceholderResponse");
    }
}
