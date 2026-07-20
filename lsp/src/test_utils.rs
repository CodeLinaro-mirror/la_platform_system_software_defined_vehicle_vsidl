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

use formatter::Format;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use tempfile::TempDir;
use vsidlc_cli::{AndroidBpFormat, Cli, TextprotoFormat};

pub(crate) fn setup_test_catalog() -> TempDir {
    let temp_dir = TempDir::new().expect("Failed to create temp dir");

    // Create a placeholder VSIDL file
    let vsidl_path = temp_dir.path().join("test.vsidl");
    let mut vsidl_file = File::create(&vsidl_path).expect("Failed to create vsidl file");
    let file_content = r##"package: "com.sdv.tm"
service_bundle {
  name: "Manager"

  publisher {
    message: "com.sdv.tm.TirePressure"
    channel: "FRONT_RIGHT"
    topic: "front-right"
    capacity: 8
  }

  subscriber {
    message: "TirePressure"
    channel: "FRONT_RIGHT"
    topic: "front-right"
  }
}"##;
    vsidl_file.write_all(file_content.as_bytes()).expect("Failed to write to vsidl file");

    // Create a placeholder proto file
    let proto_dir = temp_dir.path().join("protos");
    std::fs::create_dir(&proto_dir).expect("Failed to create protos dir");
    let proto_path = proto_dir.join("test.proto");
    let mut proto_file = File::create(&proto_path).expect("Failed to create proto file");
    let file_content = r##"syntax = "proto3";
package com.sdv.tm;

import "google/protobuf/empty.proto";
import "sdv/vsidl/v1/annotations.proto";

enum Location {
  FRONT_LEFT = 0;
  FRONT_RIGHT = 1;
}

/// Here's a multi-line
/// Doc String for TirePressure
message TirePressure {
  option (.sdv.vsidl.v1.publication) = {
    instances_enum: "Location"
    message_count: 8
    model: SINGLE_PUB
  };

  uint32 pressure = 1;
}

service TestService { rpc Do(google.protobuf.Empty) returns (google.protobuf.Empty); }"##;
    proto_file.write_all(file_content.as_bytes()).expect("Failed to write to proto file");

    // Create a placeholder Android.bp file
    let android_bp_path = temp_dir.path().join("Android.bp");
    let mut android_bp_file = File::create(&android_bp_path).expect("Failed to create Android.bp");
    let file_content = r##"rust_protobuf {
name: "test_proto"
protos: ["protos/*.proto"],
crate_name: "test_proto",
}
    "##;
    android_bp_file.write_all(file_content.as_bytes()).expect("Failed to write to Android.bp");

    // Create a system.vsidl file
    let system_vsidl_path = temp_dir.path().join("system.vsidl");
    let mut system_vsidl_file =
        File::create(&system_vsidl_path).expect("Failed to create system.vsidl");
    let file_content = r##"package: "com.sdv.system"
host {
  name: "host1"
  vm {
    name: "vm1"
    instance {
      service_bundle_manifest: "com.sdv.tm.Manager"
      name: "manager-inst"
      qos {
        topic: "front-right"
        config {
          qos_period_threshold_ms: 8
        }
      }
    }
  }
}
"##;
    system_vsidl_file.write_all(file_content.as_bytes()).expect("Failed to write to system.vsidl");

    // Create a apex.vsidl file
    let apex_vsidl_path = temp_dir.path().join("apex.vsidl");
    let mut apex_vsidl_file = File::create(&apex_vsidl_path).expect("Failed to create apex.vsidl");
    let file_content = r##"package: "com.sdv"
apex {
  name: "tm"
  service_bundle_manifest {
    name: "Manager"
    service_bundle: "com.sdv.tm.Manager"
  }
}
"##;
    apex_vsidl_file.write_all(file_content.as_bytes()).expect("Failed to write to apex.vsidl");

    temp_dir
}

#[allow(dead_code)]
pub(crate) fn setup_mock_cli(temp_dir: &TempDir) -> Cli {
    Cli {
        catalog_path: Some(PathBuf::from(temp_dir.path())),
        output_path: None,
        recursive: None,
        purge: false,
        ignore: Vec::new(),
        no_pest: false,
        dependency_catalog_path: Vec::new(),
        rust_formatter: Format::None,
        android_bp_formatter: AndroidBpFormat::None,
        textproto_formatter: TextprotoFormat::None,
        explain: None,
        genrule: false,
        no_genrule: true,
        apex: false,
        services: false,
        target_api: "pdk29".to_string(),
        no_warn: true,
        lsp: true,
        hwc: None,
        save_symbol_table: false,
        load_symbol_table: None,
    }
}
