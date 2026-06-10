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

use protobuf::{Message, MessageFull};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Serializes a protobuf message to JSON using protobuf_json_mapping.
pub fn serialize_proto<M, S>(message: &M, serializer: S) -> Result<S::Ok, S::Error>
where
    M: Message + MessageFull,
    S: Serializer,
{
    let options = protobuf_json_mapping::PrintOptions {
        always_output_default_values: true,
        ..Default::default()
    };
    let json_string = protobuf_json_mapping::print_to_string_with_options(message, &options)
        .map_err(|e| serde::ser::Error::custom(format!("Protobuf to JSON error: {}", e)))?;
    let json_value: serde_json::Value = serde_json::from_str(&json_string)
        .map_err(|e| serde::ser::Error::custom(format!("JSON parsing error: {}", e)))?;
    json_value.serialize(serializer)
}

/// Deserializes a protobuf message from JSON using protobuf_json_mapping.
pub fn deserialize_proto<'de, M, D>(deserializer: D) -> Result<M, D::Error>
where
    M: Message + MessageFull,
    D: Deserializer<'de>,
{
    let json_value = serde_json::Value::deserialize(deserializer)?;
    let json_string = json_value.to_string();
    protobuf_json_mapping::parse_from_str(&json_string)
        .map_err(|e| serde::de::Error::custom(format!("JSON to Protobuf error: {}", e)))
}

/// Serializes an optional protobuf message to JSON.
pub fn serialize_proto_opt<M, S>(message: &Option<M>, serializer: S) -> Result<S::Ok, S::Error>
where
    M: Message + MessageFull,
    S: Serializer,
{
    match message {
        Some(m) => serialize_proto(m, serializer),
        None => serializer.serialize_none(),
    }
}

/// Deserializes an optional protobuf message from JSON.
pub fn deserialize_proto_opt<'de, M, D>(deserializer: D) -> Result<Option<M>, D::Error>
where
    M: Message + MessageFull,
    D: Deserializer<'de>,
{
    let option: Option<serde_json::Value> = Option::deserialize(deserializer)?;
    match option {
        Some(value) => {
            let json_string = value.to_string();
            let m = protobuf_json_mapping::parse_from_str(&json_string)
                .map_err(|e| serde::de::Error::custom(format!("JSON to Protobuf error: {}", e)))?;
            Ok(Some(m))
        }
        None => Ok(None),
    }
}

/// Serializes a vector of protobuf messages to JSON.
pub fn serialize_proto_vec<M, S>(messages: &[M], serializer: S) -> Result<S::Ok, S::Error>
where
    M: MessageFull,
    S: Serializer,
{
    use serde::ser::SerializeSeq;
    let mut seq = serializer.serialize_seq(Some(messages.len()))?;
    let options = protobuf_json_mapping::PrintOptions {
        always_output_default_values: true,
        ..Default::default()
    };
    for m in messages {
        let json_string = protobuf_json_mapping::print_to_string_with_options(m, &options)
            .map_err(|e| serde::ser::Error::custom(format!("Protobuf to JSON error: {}", e)))?;
        let json_value: serde_json::Value = serde_json::from_str(&json_string)
            .map_err(|e| serde::ser::Error::custom(format!("JSON parsing error: {}", e)))?;
        seq.serialize_element(&json_value)?;
    }
    seq.end()
}

/// Deserializes a vector of protobuf messages from JSON.
pub fn deserialize_proto_vec<'de, M, D>(deserializer: D) -> Result<Vec<M>, D::Error>
where
    M: MessageFull,
    D: Deserializer<'de>,
{
    let list: Vec<serde_json::Value> = Vec::deserialize(deserializer)?;
    let mut result = Vec::with_capacity(list.len());
    for value in list {
        let json_string = value.to_string();
        let m = protobuf_json_mapping::parse_from_str(&json_string)
            .map_err(|e| serde::de::Error::custom(format!("JSON to Protobuf error: {}", e)))?;
        result.push(m);
    }
    Ok(result)
}

pub mod message_size_serde {
    use sdv_proto_utils::MessageSize;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S>(val: &MessageSize, s: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        s.serialize_u64(val.size as u64)
    }

    pub fn deserialize<'de, D>(d: D) -> Result<MessageSize, D::Error>
    where
        D: Deserializer<'de>,
    {
        let size = usize::deserialize(d)?;
        Ok(MessageSize { size, size_constraints: Default::default() })
    }
}

pub mod message_size_opt_serde {
    use sdv_proto_utils::MessageSize;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S>(val: &Option<MessageSize>, s: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match val {
            Some(v) => super::message_size_serde::serialize(v, s),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D>(d: D) -> Result<Option<MessageSize>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let option: Option<usize> = Option::deserialize(d)?;
        match option {
            Some(size) => Ok(Some(MessageSize { size, size_constraints: Default::default() })),
            None => Ok(None),
        }
    }
}

pub mod enum_serde {
    use protobuf::Enum;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<E, S>(val: &E, s: S) -> Result<S::Ok, S::Error>
    where
        E: Enum,
        S: Serializer,
    {
        s.serialize_i32(val.value())
    }

    pub fn deserialize<'de, E, D>(d: D) -> Result<E, D::Error>
    where
        E: Enum,
        D: Deserializer<'de>,
    {
        let v = i32::deserialize(d)?;
        E::from_i32(v).ok_or_else(|| serde::de::Error::custom(format!("Invalid enum value: {}", v)))
    }
}
