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

pub mod apex_data;
pub mod collect_apex_data;
pub mod copy_apex_overrides;
pub mod generate_apex_metadata;
pub mod generate_authz_configs;
pub mod generate_diagnostics;
pub mod generate_diagnostics_config;
pub mod generate_health_configs;
pub mod generate_main_android_bp;
pub mod generate_orchestration_configs;
pub mod generate_readme;
pub mod generate_rpc;
pub mod generate_service_bundle;
pub mod generate_services;
pub mod generate_someip_config;
pub mod generate_vsidl_config;
pub mod initialize_handlebars;
pub mod setup_output_directory;
