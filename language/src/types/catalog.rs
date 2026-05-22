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

use crate::AndroidBpFile;
use lazy_static::lazy_static;
use protobuf::descriptor::FileDescriptorProto;
use std::path::PathBuf;
use vsidl_v1::syntax::VsidlEntry;

lazy_static! {
    /// Lazily initialized static vector holding metadata and file descriptors for implicitly included protobuf files.
    /// These include well-known protobuf types and VSIDL annotations.
    pub(crate) static ref IMPLICIT_DEPENDENCIES_PROTO_FILE_DESCRIPTORS: Vec<(ProtoBuildTargetMetadata, FileDescriptorProto)> = {
        let mut fds: Vec<_> = sdv_vsidl_common::WELLKNOWN_PROTOS_TO_DESCRIPTOR
            .values()
            .map(|fd| {
                (
                    ProtoBuildTargetMetadata {
                        folder: PathBuf::from(""),
                        target_name: Some("libprotobuf".to_string()),
                        crate_name: Some("protobuf::well_known_types".to_string()),
                    },
                    fd.proto().clone(),
                )
            })
            .collect();
        fds.push((
            ProtoBuildTargetMetadata {
                folder: PathBuf::from(""),
                target_name: Some("libvsidl_v1_stdlib_proto_rs".to_string()),
                crate_name: Some("vsidl_v1_stdlib".to_string()),
            },
            vsidl_v1::annotations::file_descriptor().proto().clone(),
        ));
        fds
    };
}

#[derive(Clone, Debug, PartialEq)]
/// Metadata for protobuf build target (required to generate Rust MW).
///
/// This struct holds information about the build context of a protobuf file,
/// such as its location and associated build target names.
pub struct ProtoBuildTargetMetadata {
    /// The root folder of the catalog or dependency where the proto file resides.
    pub folder: PathBuf,
    /// The name of the build target (`rust_protobuf` name in `Android.bp`).
    pub target_name: Option<String>,
    /// The Rust crate name associated with the `rust_protobuf` target.
    pub crate_name: Option<String>,
}

#[derive(Clone, Debug)]
/// Compiled in-memory representation of a VSIDL catalog and its dependencies.
///
/// This struct aggregates all the parsed information from `.vsidl`, `.proto`,
/// and `Android.bp` files found within the main catalog directory and any specified
/// dependency directories.
pub struct Catalog {
    /// A collection of protobuf [FileDescriptorProto] objects, each paired with its
    /// corresponding [ProtoBuildTargetMetadata]. This includes descriptors from the
    /// main catalog, dependencies, and implicitly included well-known types.
    pub proto_descriptors: Vec<(ProtoBuildTargetMetadata, FileDescriptorProto)>,
    /// A list of parsed [VsidlEntry] objects representing the VSIDL definitions
    /// found in dependency catalogs.
    pub dependencies_vsidl_files: Vec<VsidlEntry>,
    /// A list of pairs, where each pair contains the relative path (within the catalog directory)
    /// and the parsed [VsidlEntry] for a VSIDL file found in the main catalog directory.
    pub catalog_vsidl_files: Vec<(PathBuf, VsidlEntry)>,
    /// A list of parsed [AndroidBpFile] objects representing the `Android.bp` files
    /// found within the catalog and dependency directories.
    pub android_bp_files: Vec<AndroidBpFile>,
    /// The absolute path to the root of the main catalog.
    pub catalog_path: Option<PathBuf>,
    /// The list of dependencies path
    pub dependencies_path: Vec<PathBuf>,
}

impl Catalog {
    /// Creates a new, empty [Catalog] instance, pre-populated with implicit protobuf dependencies.
    ///
    /// The implicit dependencies include standard Google well-known types and VSIDL annotations.
    ///
    /// # Returns
    ///
    /// An initialized [Catalog] with empty lists for catalog/dependency files and
    /// pre-filled implicit protobuf descriptors.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            proto_descriptors: IMPLICIT_DEPENDENCIES_PROTO_FILE_DESCRIPTORS.clone(),
            dependencies_vsidl_files: Vec::new(),
            catalog_vsidl_files: Vec::new(),
            android_bp_files: Vec::new(),
            catalog_path: None,
            dependencies_path: Vec::new(),
        }
    }
}
