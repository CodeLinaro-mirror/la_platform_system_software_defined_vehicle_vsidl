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

use std::path::PathBuf;

/// Represents the extracted information from a `rust_protobuf` target within an Android.bp file.
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct RustProtobufInfo {
    /// The value of the `name` field in the `rust_protobuf` target.
    pub name: String,
    /// The value of the `crate_name` field in the `rust_protobuf` target.
    pub crate_name: String,
    /// A list of strings representing the entries in the `protos` field.
    /// These can be direct file paths, globs, or references to `filegroup` targets (prefixed with ':').
    pub protos: Vec<String>,
}

/// Represents the extracted information from a `filegroup` target within an Android.bp file.
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct FilegroupInfo {
    /// The value of the `name` field in the `filegroup` target.
    pub name: String,
    /// A list of strings representing the entries in the `srcs` field.
    /// These are typically file paths or globs.
    pub srcs: Vec<String>,
}

/// Represents an Android.bp file and its extracted information relevant to VSIDL processing.
#[derive(Debug, Clone)]
pub struct AndroidBpFile {
    /// The absolute path to the Android.bp file.
    pub file_path: PathBuf,
    /// The raw string content of the Android.bp file.
    pub content: String,
    /// A list of `rust_protobuf` targets found within the file.
    pub rust_protobuf_targets: Vec<RustProtobufInfo>,
    /// A list of `filegroup` targets found within the file.
    pub filegroup_targets: Vec<FilegroupInfo>,
}
