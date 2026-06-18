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
use vsidl_v1::id_mapping::some_ip_to_sdv::RpcMapping;
use vsidl_v1::span::Span;

/// Symbol representing a SOME/IP RPC Server definition within the SOME/IP broker.
///
/// This struct holds information about a specific RPC server declared in a `someip_to_sdv` block,
/// including its AST node, common symbol properties and the service it provides. It allows accessing
/// the underlying [RpcMapping] AST node via `Deref`.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct SomeIpRpcServerSymbol {
    /// The original VSIDL AST node ([RpcMapping]) this symbol was created from.
    #[serde(
        serialize_with = "vsidl_v1_common::serde_utils::serialize_proto",
        deserialize_with = "vsidl_v1_common::serde_utils::deserialize_proto"
    )]
    pub ast_node: RpcMapping,
    /// Common information shared across all symbol types (like ID, name, scope).
    pub symbol: SymbolCommon,
    /// The message mappings for the methods associated with the SOME/IP server. This is a map from method name
    /// to a pair of [SymbolId]s representing the request and response message that should be used for translation
    /// by the SOME/IP broker. Note that these may be different from the actual messages defined the proto service
    /// methods.
    pub(crate) method_message_mappings: HashMap<String, (SymbolId, SymbolId)>,
    /// Symbol ID of the [ServiceBundleSymbol] this server belongs to. Requires the symbol table to be linked.
    pub(crate) service_mapping: Option<SymbolId>,
    /// Symbol ID of the [ProtoRpcServiceSymbol] provided by this server. Requires the symbol table to be linked.
    pub(crate) provided_service: Option<SymbolId>,
    /// Symbol ID of the [RpcChannelSymbol] used by this server. Requires the symbol table to be linked.
    pub(crate) channel: Option<SymbolId>,
}

// Implements Deref for the ast_node field, allowing direct access to the RpcMapping fields.
implement_ast_node_deref!(SomeIpRpcServerSymbol, RpcMapping);

impl SomeIpRpcServerSymbol {
    // This macro implements accessors for SymbolCommon, allowing access to its fields directly.
    implement_symbol_deref!();

    /// Returns the [ProtoMessageSymbol]s associated with this server's mapped methods.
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

    /// Returns the [ProtoRpcServiceSymbol] associated with this server.
    ///
    /// # Parameters
    ///
    /// * `symbol_table` - The linked symbol table to resolve the service ID.
    ///
    /// # Returns
    ///
    /// The [ProtoRpcServiceSymbol] that this server provides.
    ///
    /// # Panics
    ///
    /// * If the symbol table is not linked.
    pub fn service<'a>(&self, symbol_table: &'a SymbolTable) -> &'a ProtoRpcServiceSymbol {
        symbol_table.panic_if_not_linked();
        symbol_table.get_proto_rpc_service_symbol(&self.provided_service.clone().unwrap()).unwrap()
    }

    /// Returns the [RpcChannelSymbol] associated with this server.
    ///
    /// # Parameters
    ///
    /// * `symbol_table` - The linked symbol table to resolve the channel ID.
    ///
    /// # Returns
    ///
    /// The [RpcChannelSymbol] that this server uses.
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
