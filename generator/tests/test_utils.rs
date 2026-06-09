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

use std::path::Path;
use vsidl_v1_parser::specific_symbols::service_bundle_symbol::{
    ServiceBundleSource, ServiceBundleSymbol,
};
use vsidl_v1_parser::{Catalog, SymbolTable};
use vsidlc_cli::VsidlcCommonCli;

pub fn build_test_vsidlc() -> VsidlcCommonCli {
    VsidlcCommonCli {
        catalog_path: Path::new("tests/data/catalog/").to_path_buf(),
        dependency_catalog_path: Vec::from([Path::new("diagnostics/vsidl/v1/").to_path_buf()]),
        genrule: false,
        ignore: vec!["E611".to_string()],
        ..Default::default()
    }
}

pub fn build_catalog() -> Catalog {
    let test_cli = build_test_vsidlc();
    test_cli
        .create_catalog_using_pest(Some(Path::new("./").to_path_buf()))
        .expect("Unable to create catalog")
}

pub fn form_bundles(catalog: &Catalog) -> (Vec<ServiceBundleSymbol>, SymbolTable) {
    let test_cli = build_test_vsidlc();
    let symbol_table = test_cli
        .create_symbol_table_from_catalog(catalog)
        .expect("Input files could not be compiled");
    let mut bundles: Vec<ServiceBundleSymbol> = symbol_table
        .get_all_service_bundle_symbols()
        .iter()
        .filter(|bundle| bundle.source == ServiceBundleSource::CATALOG)
        .cloned()
        .cloned()
        .collect();
    bundles.sort_by_key(|sb| sb.file_path.clone());
    (bundles, symbol_table)
}

pub fn build_test_vsidlc_soa() -> VsidlcCommonCli {
    VsidlcCommonCli {
        catalog_path: Path::new("tests/data/soa/catalog/").to_path_buf(),
        dependency_catalog_path: [].to_vec(),
        target_api: "latest".to_string(),
        genrule: false,
        ignore: vec!["E611".to_string()],
        ..Default::default()
    }
}

pub fn build_catalog_soa() -> Catalog {
    let test_cli = build_test_vsidlc_soa();
    test_cli
        .create_catalog_using_pest(Some(Path::new("./").to_path_buf()))
        .expect("Unable to create catalog")
}

pub fn form_bundles_soa(catalog: &Catalog) -> (Vec<ServiceBundleSymbol>, SymbolTable) {
    let test_cli = build_test_vsidlc_soa();
    let symbol_table = test_cli
        .create_symbol_table_from_catalog(catalog)
        .expect("Input files could not be compiled");
    let mut bundles: Vec<ServiceBundleSymbol> = symbol_table
        .get_all_service_bundle_symbols()
        .iter()
        .filter(|bundle| bundle.source == ServiceBundleSource::CATALOG)
        .cloned()
        .cloned()
        .collect();
    bundles.sort_by_key(|sb| sb.file_path.clone());
    (bundles, symbol_table)
}
