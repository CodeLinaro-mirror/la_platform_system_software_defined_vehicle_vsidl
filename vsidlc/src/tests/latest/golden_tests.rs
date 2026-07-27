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

use anyhow::Result;
use clap::Parser;
use std::fs;
use std::path::Path;
use vsidlc_mod::{Cli, execute};

#[path = "../common/mod.rs"]
mod common;
use common::*;

const GOLDEN_TEST_RUST_OUTPUT_DIR: &str = "golden_test_rust_output";
const GOLDEN_TEST_GENRULE_OUTPUT_DIR: &str = "golden_test_genrule_output";
const GOLDEN_TEST_SYSTEM_GRAPH_OUTPUT_DIR: &str = "golden_test_system_graph_output";
const GOLDEN_TEST_RUNTIME_CONFIGS_OUTPUT_DIR: &str = "golden_test_runtime_configs_output";
const GOLDEN_TEST_UPDATE_MESSAGE: &str = r#"
    [ACTION REQUIRED]
    To accept these changes, please run:
    ```
    ${ANDROID_BUILD_TOP}/system/software_defined_vehicle/vsidl/vsidlc/src/tests/latest/update_golden_catalog_generated_code.py
    ```
"#;

#[cfg(test)]
mod test {
    use super::*;

    const CATALOG_LIST: &[(&str, &str, &str)] = &[
        ("./src/tests/catalogs/catalog", "", "./src/tests/latest/golden_catalog_rs"),
        (
            "./src/tests/catalogs/catalog_single_filegroup",
            "",
            "./src/tests/latest/golden_catalog_single_filegroup_rs",
        ),
        (
            "./src/tests/catalogs/catalog_single_filegroup_upperfolder",
            "",
            "./src/tests/latest/golden_catalog_single_filegroup_upperfolder_rs",
        ),
        (
            "./src/tests/catalogs/catalog_two_folders",
            "",
            "./src/tests/latest/golden_catalog_two_folders_rs",
        ),
        (
            "./src/tests/catalogs/catalog_two_folders_one_bp",
            "",
            "./src/tests/latest/golden_catalog_two_folders_one_bp_rs",
        ),
        (
            "./src/tests/catalogs/catalog_without_androidbp",
            "./src/tests/catalogs/catalog",
            "./src/tests/latest/golden_catalog_without_androidbp_rs",
        ),
        (
            "./src/tests/catalogs/catalog_with_subfolder",
            "",
            "./src/tests/latest/golden_catalog_with_subfolder_rs",
        ),
        (
            "./src/tests/catalogs/catalog_multiple_servers",
            "",
            "./src/tests/latest/golden_catalog_multiple_servers_rs",
        ),
    ];

    #[test]
    fn test_run_golden_tests() {
        // GIVEN all golden tests
        for (catalog, dep, golden_dir) in CATALOG_LIST {
            let result = run_golden_test(
                catalog,
                dep,
                golden_dir,
                GOLDEN_TEST_RUST_OUTPUT_DIR,
                Some("rust"),
                &["--no-genrule"],
                "latest",
            );
            assert!(result.is_ok(), "{}", GOLDEN_TEST_UPDATE_MESSAGE);
        }
    }

    #[test]
    fn test_run_golden_tests_genrule() {
        // GIVEN all golden tests for -genrule flag
        let catalog_list =
            [("./src/tests/catalogs/catalog", "", "./src/tests/latest/genrule_golden/catalog")];

        for (catalog, dep, golden_dir) in catalog_list {
            let result = run_golden_test(
                catalog,
                dep,
                golden_dir,
                GOLDEN_TEST_GENRULE_OUTPUT_DIR,
                Some("rust"),
                &[],
                "latest",
            );
            assert!(result.is_ok(), "{}", GOLDEN_TEST_UPDATE_MESSAGE);
        }
    }

    #[test]
    fn test_run_system_graph_golden_test() {
        let result = run_golden_test(
            "./src/tests/catalogs/system_graph",
            "",
            "./src/tests/latest/golden_system_graph",
            GOLDEN_TEST_SYSTEM_GRAPH_OUTPUT_DIR,
            None,
            &["--apex", "--no-genrule"],
            "latest",
        );
        assert!(result.is_ok(), "{}", GOLDEN_TEST_UPDATE_MESSAGE);
    }

    #[test]
    fn test_serialization_deserialization() {
        let catalog = "./src/tests/catalogs/catalog";
        let golden_dir = "./src/tests/latest/golden_catalog_rs";
        let output_dir = "./serialization_test";
        let output_dir_2 = "./deserialization_test";

        fs::create_dir_all(output_dir).expect("Failed to create output_dir");
        fs::create_dir_all(output_dir_2).expect("Failed to create output_dir_2");

        // 1. Run with --save-symbol-table
        // This will generate code AND save the symbol table to output_dir/symbol_table.json
        let result = run_golden_test(
            catalog,
            "",
            golden_dir,
            output_dir,
            Some("rust"),
            &["--no-genrule", "--save-symbol-table"],
            "latest",
        );
        assert!(result.is_ok(), "{}: {:?}", GOLDEN_TEST_UPDATE_MESSAGE, result.err());

        // 2. Verify symbol_table.json was created
        let symbol_table_path = Path::new(output_dir).join("generated").join("symbol_table.json");
        assert!(symbol_table_path.exists(), "symbol_table.json not found");

        // 3. Run with --load-symbol-table
        // We use a different output directory to ensure it's not just using leftover files
        let result = run_golden_test(
            catalog,
            "",
            golden_dir,
            output_dir_2,
            Some("rust"),
            &["--no-genrule", "--load-symbol-table", symbol_table_path.to_str().unwrap()],
            "latest",
        );
        assert!(result.is_ok(), "{}: {:?}", GOLDEN_TEST_UPDATE_MESSAGE, result.err());

        // Cleanup
        let _ = fs::remove_dir_all(output_dir);
        let _ = fs::remove_dir_all(output_dir_2);
    }

    #[test]
    fn test_run_runtime_configs_golden_test() {
        let result = run_golden_test(
            "./src/tests/catalogs/runtime_configs",
            "diagnostics/vsidl/v1",
            "./src/tests/latest/golden_runtime_configs",
            GOLDEN_TEST_RUNTIME_CONFIGS_OUTPUT_DIR,
            None,
            &["--apex", "--no-genrule"],
            "latest",
        );
        assert!(result.is_ok(), "{}", GOLDEN_TEST_UPDATE_MESSAGE);
    }

    #[test]
    fn test_double_execution_only_write_files_once() -> Result<()> {
        // GIVEN a list of vsidlc command line argument
        let args = vec![
            "fakeCommand",
            "--no-warn",
            "--catalog-path",
            "./src/tests/catalogs/catalog",
            "--output-path",
            "./duplicate_write_test",
            "--rust-formatter",
            "none",
            "--target-api",
            "latest",
            "--no-genrule",
        ];
        fs::create_dir_all("./duplicate_write_test")?;

        // WHEN executing vsidlc
        let result = execute(Cli::parse_from(args.clone()));
        assert!(result.is_ok());

        // THEN files are written with current timestamp
        let generated_android_bp = Path::new(
            "./duplicate_write_test/generated/rust/service_bundles/sdv/golden/golden_tire_alert/Android.bp",
        );
        let rust = Path::new(
            "./duplicate_write_test/generated/rust/service_bundles/sdv/golden/golden_tire_alert/service_bundle.rs",
        );
        let initial_timestamp_android_bp = fs::metadata(generated_android_bp)
            .expect("Failed to get metadata")
            .modified()
            .expect("Failed to get modified time");
        let initial_timestamp_rs = fs::metadata(rust)
            .expect("Failed to get metadata")
            .modified()
            .expect("Failed to get modified time");

        // AND WHEN executing vsidlc AGAIN
        let result = execute(Cli::parse_from(args));

        // THEN result is valid
        assert!(result.is_ok());

        // AND THEN the modification time does not change
        let final_timestamp_android_bp = fs::metadata(generated_android_bp)
            .expect("Failed to get metadata")
            .modified()
            .expect("Failed to get modified time");
        let final_timestamp_rs = fs::metadata(rust)
            .expect("Failed to get metadata")
            .modified()
            .expect("Failed to get modified time");
        assert_eq!(initial_timestamp_android_bp, final_timestamp_android_bp);
        assert_eq!(initial_timestamp_rs, final_timestamp_rs);
        Ok(())
    }
}
