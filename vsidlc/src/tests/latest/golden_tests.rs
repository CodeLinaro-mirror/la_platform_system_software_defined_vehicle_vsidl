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

use anyhow::{Context, Result};
use clap::Parser;
use protobuf::Message;
use regex::Regex;
use std::collections::BTreeMap;
use std::fs;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;

use vsidl_v1::diagnostics_syntax::DiagnosticsDeclaration;
use vsidl_v1::runtime_config::SomeipRuntimeConfig;
use vsidl_v1::runtime_config::VsidlRuntimeConfig;
use vsidl_v1::someip::some_ip_mapping::Mapping_type;
use vsidlc_mod::{Cli, execute};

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

/// Runs a golden test for the VSIDL compiler.
///
/// This function takes paths to a catalog, an optional dependency catalog, and
/// a directory containing golden files. It then executes the VSIDL compiler,
/// generating code for the given catalog and comparing the output with the
/// golden files to ensure correctness.
///
/// # Arguments
///
/// * `catalog` - The path to the VSIDL catalog.
/// * `dependency_catalog` - The optional path to a dependency catalog, or an
///   empty string if no dependencies exist.
/// * `golden_dir` - The path to the directory containing the golden files for
///   comparison.
/// * `output_dir` - The path to the directory where the generated code will be
///   written.
/// * `extra_args` - A slice of extra arguments to pass to the vsidlc command.
///
/// # Returns
///
/// * `Ok(())` - If the golden test passes, meaning the generated code matches
///   the golden files.
/// * `Err(anyhow::Error)` - If the test fails due to code generation errors or
///   mismatches with the golden files.
fn run_golden_test(
    catalog: &str,
    dependency_catalog: &str,
    golden_dir: &str,
    output_dir: &str,
    compare_sub_dir: Option<&str>,
    extra_args: &[&str],
) -> Result<()> {
    let catalog_path = Path::new(".").join(catalog);
    let golden_dir = Path::new(".").join(golden_dir);
    let output_dir = Path::new(".").join(output_dir);

    fs::create_dir_all(&output_dir)?;

    // Run vsidlc to generate code
    let mut cmd = vec![
        "fakeCommand",
        "--catalog-path",
        catalog_path.to_str().unwrap(),
        "--output-path",
        output_dir.to_str().unwrap(),
        "--purge",
        "--no-warn",
        "--rust-formatter",
        "pretty-please",
        "--android-bp-formatter",
        "none",
        "--textproto-formatter",
        "none",
        "--target-api",
        "latest",
    ];

    if !dependency_catalog.is_empty() {
        cmd.push("--dependency-catalog-path");
        cmd.push(dependency_catalog);
    }

    cmd.extend_from_slice(extra_args);

    // THEN code is generated without errors
    let result = execute(Cli::parse_from(cmd));
    if result.is_err() {
        panic!("Error: {:?}", result.err().unwrap());
    }
    rename_generated_files(&output_dir.to_path_buf())?;

    // Compare generated files with golden files
    let actual_output_dir = output_dir.join("generated");
    let actual_output_dir = if let Some(sub_dir) = compare_sub_dir {
        actual_output_dir.join(sub_dir)
    } else {
        actual_output_dir
    };
    compare_directories(&golden_dir, &actual_output_dir)?;

    Ok(())
}

/// Reads bytes from a file and parses them into a proto message
fn read_proto_from_file<T: Message>(path: &Path) -> anyhow::Result<T> {
    let content = fs::read(path).with_context(|| format!("Failed to read file: {path:#?}"))?;
    T::parse_from_bytes(&content)
        .with_context(|| format!("Failed to parse proto from file: {path:#?}"))
}

/// Sorts repeated fields within the config to ensure deterministic comparison.
fn normalize_vsidl_runtime_config(config: &mut VsidlRuntimeConfig) {
    // 1. Sort UnitTypeDescriptorMapping
    // We sort by package, then bundle, then type name to create a unique order.
    config.unit_type_mapping.sort_by(|a, b| {
        a.package_name
            .cmp(&b.package_name)
            .then_with(|| a.service_bundle_name.cmp(&b.service_bundle_name))
            .then_with(|| a.type_name.cmp(&b.type_name))
    });

    // 2. Sort MessageDescriptorMapping
    // Sort simply by the message name.
    config.descriptor_mapping.sort_by(|a, b| a.message_name.cmp(&b.message_name));

    // 3. Sort FileDescriptorProto
    // These are standard google protos, usually sorted by the file name.
    config.file_descriptor_proto.sort_by(|a, b| a.name().cmp(b.name()));
}

/// Strips all non-deterministic information from a debug string representation of a proto message.
fn strip_non_deterministic(s: &str) -> String {
    let mut s = s.to_string();

    // Normalize file paths to avoid absolute path mismatches
    let re_file_path = Regex::new(r#"file_path\s*:\s*"[^"]*""#).unwrap();
    s = re_file_path.replace_all(&s, r#"file_path: "STRIPPED""#).to_string();

    // Strip Spans, SpecialFields, and any maps {} or lists [] from the inside out
    // This works because we use a loop to handle nested structures.
    let re_span = Regex::new(r#"Span\s*\{[^{}]*\}"#).unwrap();
    let re_special = Regex::new(r#"SpecialFields\s*\{[^{}]*\}"#).unwrap();
    let re_map = Regex::new(r#"\{[^{}]*\}"#).unwrap();
    let re_list = Regex::new(r#"\[[^\[\]]*\]"#).unwrap();

    loop {
        let old_s = s.clone();
        s = re_span.replace_all(&s, "Span {}").to_string();
        s = re_special.replace_all(&s, "SpecialFields {}").to_string();
        s = re_map.replace_all(&s, "{}").to_string();
        s = re_list.replace_all(&s, "[]").to_string();
        if s == old_s {
            break;
        }
    }

    s
}

fn compare_vsidl_runtime_config_proto_files(
    golden_path: &Path,
    generated_path: &Path,
) -> Result<()> {
    let mut golden_proto: VsidlRuntimeConfig =
        read_proto_from_file(golden_path).unwrap_or_else(|e| {
            // Panic with a clear error message if the file can't be read.
            panic!("Failed to build read golden file {:?}: {}", golden_path, e)
        });

    let mut generated_proto: VsidlRuntimeConfig = read_proto_from_file(generated_path)
        .unwrap_or_else(|e| panic!("Failed to read generated file {:?}: {}", generated_path, e));

    // Normalize both protos before comparison
    normalize_vsidl_runtime_config(&mut golden_proto);
    normalize_vsidl_runtime_config(&mut generated_proto);

    let golden_debug = strip_non_deterministic(&format!("{:?}", golden_proto));
    let generated_debug = strip_non_deterministic(&format!("{:?}", generated_proto));

    if golden_debug != generated_debug {
        fs::write("/tmp/golden_vsidl.txt", &golden_debug).unwrap();
        fs::write("/tmp/generated_vsidl.txt", &generated_debug).unwrap();
        let output = Command::new("diff")
            .arg("-u")
            .arg("/tmp/golden_vsidl.txt")
            .arg("/tmp/generated_vsidl.txt")
            .output()
            .unwrap();
        panic!("VsidlRuntimeConfig mismatch:\n{}", String::from_utf8_lossy(&output.stdout));
    }
    Ok(())
}

/// Sorts repeated fields and maps within the config to ensure deterministic comparison.
fn normalize_someip_runtime_config(config: &mut SomeipRuntimeConfig) {
    // Sort the main some_ip_mapping array.
    config.some_ip_mapping.sort_by(|a, b| match (&a.mapping_type, &b.mapping_type) {
        (Some(Mapping_type::SdvTypeMapping(a_map)), Some(Mapping_type::SdvTypeMapping(b_map))) => {
            a_map
                .someip_service_id
                .cmp(&b_map.someip_service_id)
                .then_with(|| a_map.unit_type.package_name.cmp(&b_map.unit_type.package_name))
                .then_with(|| a_map.unit_type.type_name.cmp(&b_map.unit_type.type_name))
        }
        (
            Some(Mapping_type::SomeipServiceMapping(a_map)),
            Some(Mapping_type::SomeipServiceMapping(b_map)),
        ) => a_map.someip_service_id.cmp(&b_map.someip_service_id),
        (Some(Mapping_type::SdvTypeMapping(_)), Some(Mapping_type::SomeipServiceMapping(_))) => {
            std::cmp::Ordering::Less
        }
        (Some(Mapping_type::SomeipServiceMapping(_)), Some(Mapping_type::SdvTypeMapping(_))) => {
            std::cmp::Ordering::Greater
        }
        (None, None) => std::cmp::Ordering::Equal,
        (Some(_), None) => std::cmp::Ordering::Greater,
        (None, Some(_)) => std::cmp::Ordering::Less,
        _ => std::cmp::Ordering::Equal,
    });

    // Normalize within each mapping
    for mapping in &mut config.some_ip_mapping {
        if let Some(Mapping_type::SomeipServiceMapping(ref mut service_mapping)) =
            mapping.mapping_type
        {
            for instance in &mut service_mapping.instance {
                // Sort the sdv_topic_parameterization map by key
                let sorted_map: BTreeMap<u32, _> =
                    instance.sdv_topic_parameterization.clone().into_iter().collect();
                instance.sdv_topic_parameterization = sorted_map.into_iter().collect();
            }
        }
    }
}

fn compare_someip_runtime_config_proto_files(
    golden_path: &Path,
    generated_path: &Path,
) -> Result<()> {
    let mut golden_proto: SomeipRuntimeConfig =
        read_proto_from_file(golden_path).unwrap_or_else(|e| {
            // Panic with a clear error message if the file can't be read.
            panic!("Failed to build read golden file {:?}: {}", golden_path, e)
        });

    let mut generated_proto: SomeipRuntimeConfig = read_proto_from_file(generated_path)
        .unwrap_or_else(|e| panic!("Failed to read generated file {:?}: {}", generated_path, e));

    // Normalize both protos before comparison
    normalize_someip_runtime_config(&mut golden_proto);
    normalize_someip_runtime_config(&mut generated_proto);

    let golden_debug = strip_non_deterministic(&format!("{:?}", golden_proto));
    let generated_debug = strip_non_deterministic(&format!("{:?}", generated_proto));

    if golden_debug != generated_debug {
        fs::write("/tmp/golden_someip.txt", &golden_debug).unwrap();
        fs::write("/tmp/generated_someip.txt", &generated_debug).unwrap();
        let output = Command::new("diff")
            .arg("-u")
            .arg("/tmp/golden_someip.txt")
            .arg("/tmp/generated_someip.txt")
            .output()
            .unwrap();
        panic!("SomeipRuntimeConfig mismatch:\n{}", String::from_utf8_lossy(&output.stdout));
    }
    Ok(())
}

fn compare_diagnostics_declaration_proto_files(
    golden_path: &Path,
    generated_path: &Path,
) -> Result<()> {
    let golden_proto: DiagnosticsDeclaration =
        read_proto_from_file(golden_path).unwrap_or_else(|e| {
            // Panic with a clear error message if the file can't be read.
            panic!("Failed to build read golden file {:?}: {}", golden_path, e)
        });

    let generated_proto: DiagnosticsDeclaration = read_proto_from_file(generated_path)
        .unwrap_or_else(|e| panic!("Failed to read generated file {:?}: {}", generated_path, e));

    let golden_debug = strip_non_deterministic(&format!("{:?}", golden_proto));
    let generated_debug = strip_non_deterministic(&format!("{:?}", generated_proto));

    assert_eq!(golden_debug, generated_debug);
    Ok(())
}

/// Renames generated files by appending extensions based on their original
/// type.
///
/// This function walks through a directory and renames files with specific
/// extensions. Files ending in ".bp" are renamed to have a "_bp" extension,
/// and files ending in ".rs" are renamed to have a "_rs" extension. This is
/// required to simplify the comparison, since golden tests file uses this
/// '._bp' schema to not be detected as android build files.
///
/// # Arguments
///
/// * `generated_dir` - A [PathBuf] representing the path to the directory
///   containing the generated files.
///
/// # Returns
///
/// * `Ok(())` - If the renaming process completes successfully.
/// * `Err(anyhow::Error)` - If an error occurs during file renaming or directory
///   traversal.
fn rename_generated_files(generated_dir: &PathBuf) -> anyhow::Result<()> {
    for entry in WalkDir::new(generated_dir) {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() {
            if let Some(ext) = path.extension() {
                if ext == "bp" {
                    // golden targets shall not be captured by the build system
                    rename_file(path, "_bp")?;
                } else if ext == "rs" {
                    // golden files do not use rustfmt therefore, using `._rs` instead
                    // of simply .rs avoid those to be automatically formatted
                    // by git hook.
                    rename_file(path, "_rs")?;
                }
            }
        }
    }
    Ok(())
}

fn rename_file(path: &Path, new_extension: &str) -> anyhow::Result<()> {
    let new_path = path.with_extension(new_extension);
    fs::rename(path, new_path)?;
    Ok(())
}

fn compare_directories(golden_dir: &Path, generated_dir: &Path) -> Result<()> {
    let golden_files = list_files(golden_dir)?;
    let generated_files = list_files(generated_dir)?;

    assert_eq!(
        golden_files, generated_files,
        "File list mismatch between golden and generated directories"
    );

    for rel_path in &golden_files {
        let golden_path = golden_dir.join(rel_path);
        let generated_path = generated_dir.join(rel_path);
        compare_files(&golden_path, &generated_path)?;
    }

    Ok(())
}

fn compare_files(golden_path: &Path, generated_path: &Path) -> Result<()> {
    let extension = golden_path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if extension == "binpb" {
        let filename = golden_path.file_name().and_then(|f| f.to_str()).unwrap_or("");
        if filename.contains("vsidl-config") {
            return compare_vsidl_runtime_config_proto_files(golden_path, generated_path);
        } else if filename.contains("someip-config") {
            return compare_someip_runtime_config_proto_files(golden_path, generated_path);
        } else if filename.contains("diagnostics-config") {
            return compare_diagnostics_declaration_proto_files(golden_path, generated_path);
        }
    }

    let output = Command::new("diff")
        // The following two lines allow to skip the Copyright line
        // in the generated files, this avoid having a failing test from one year to another.
        .arg("-I")
        .arg(r"^// Copyright (C) [[:digit:]]\{4\} The Android Open Source Project$")
        // The following two lines allow to skip the vsidlc command
        // in the generated README, which is necessarily different (because of
        // different folders) for Goldens and test output
        .arg("-I")
        .arg(r"^vsidlc")
        .arg("-y")
        .arg("-N")
        .arg("--suppress-common-lines")
        .arg("--color=always")
        .arg(golden_path)
        .arg(generated_path)
        .output()?;

    if !output.status.success() {
        println!("changes detected between golden and generated files");
        println!("golden file path: {golden_path:?}");
        println!("generated file path: {generated_path:?}\n");
        println!("{}", String::from_utf8_lossy(&output.stdout));
        anyhow::bail!("Files differ");
    }

    // Since we ignore copyright header in the diff command, this is required
    // to make sure generated files contains the correct header only once.
    // JSON files do not support // or # comments, so we skip the check for them.
    let extension = golden_path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if extension != "json" {
        starts_with_copyright_header(golden_path)?;
        starts_with_copyright_header(generated_path)?;
    }

    Ok(())
}

fn starts_with_copyright_header(filepath: &Path) -> anyhow::Result<()> {
    let file =
        File::open(filepath).with_context(|| format!("Failed to open file: {:?}", filepath))?;

    // Use BufReader to avoid reading the entire file into memory
    let reader = BufReader::new(file);

    // The new header usually starts with an empty comment line, then the text.
    // We scan the first 5 lines to find the Copyright declaration.
    // Regex handles the specific text and variable year (\d{4}).
    // Supports both // and # comment styles.
    let copyright_regex =
        Regex::new(r"^(//|#)?\s+Copyright \(C\) \d{4} The Android Open Source Project")?;

    // Check the top 5 lines of the file
    for line_result in reader.lines().take(5) {
        let line = line_result?;
        if copyright_regex.is_match(&line) {
            return Ok(());
        }
    }

    anyhow::bail!(
        "AOSP Copyright header is missing or incorrect in the first 5 lines of file: {:?}",
        filepath
    );
}

fn list_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut entries = WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_type().is_file()
                && e.path().extension().is_none_or(|ext| ext != "avbpubkey" && ext != "pem")
        })
        .map(|e| e.path().strip_prefix(dir).map(|p| p.to_path_buf()))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    entries.sort();
    Ok(entries)
}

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
