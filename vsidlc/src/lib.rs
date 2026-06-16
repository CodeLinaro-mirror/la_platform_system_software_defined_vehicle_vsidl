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
//! VSIDL compiler libraries
//! Define function to reads and parses a VSIDL catalog and its dependencies.
//! Outputs middleware code for a target catalog.

use vsidl_generator as rust;
use vsidl_lsp as lsp;
pub use vsidlc_cli::{
    AndroidBpFileGroups, AndroidBpFormat, Cli, TextprotoFormat, get_catalog_android_bp,
};

use regenerator_proto::catalog::Catalog as CatalogUpdate;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use vsidl_v1_parser::{
    DetailedError, FindingCollector, FindingId, SymbolTable, get_explanation_doc,
};
use vsidlc_cli::VsidlcCommonCli;
use walkdir::{DirEntry, WalkDir};

/// Generates the middleware code from the symbol table and writes it to the
/// output path.
///
/// # Arguments
///
/// * `symbol_table` - The [SymbolTable] containing the symbols for which
///   middleware code needs to be generated.
/// * `vsidlc_common_cli` - The [VsidlcCommonCli] struct containing common CLI
///   arguments such as output path and purge option.
/// * `cli` - The [Cli] struct containing the command-line arguments.
/// * `filegroups` - The [AndroidBpFileGroups] struct containing the filegroups
///   categorized by catalog and dependencies.
///
/// # Returns
///
/// *   `Ok(())` - If the middleware code is successfully generated and written
///     to the output path.
/// *   `Err(anyhow::Error)` - If an error occurs during directory removal or
///     middleware generation.
fn generate(
    symbol_table: SymbolTable,
    catalog: vsidl_v1_parser::Catalog,
    vsidlc_common_cli: &VsidlcCommonCli,
    cli: Cli,
    filegroups: AndroidBpFileGroups,
) -> anyhow::Result<()> {
    purge_output_directories(vsidlc_common_cli, &cli)?;

    rust::generate_middleware(symbol_table, catalog, &cli, filegroups)
}

fn purge_output_directories(vsidlc_common_cli: &VsidlcCommonCli, cli: &Cli) -> anyhow::Result<()> {
    let mut generated_sources_path = vsidlc_common_cli.output_path.clone();
    generated_sources_path.push(rust::GENERATED_RS_SOURCES_DIR);
    if generated_sources_path.exists() && vsidlc_common_cli.purge && generated_sources_path.is_dir()
    {
        // Remove the target directory and its contents
        fs::remove_dir_all(generated_sources_path.clone())?;
    }

    if vsidlc_common_cli.purge && cli.apex {
        let apex_path = vsidlc_common_cli.output_path.join(rust::APEX_DIR);
        if apex_path.exists() && apex_path.is_dir() {
            fs::remove_dir_all(apex_path)?;
        }
        let vm_path = vsidlc_common_cli.output_path.join(rust::VM_DIR);
        if vm_path.exists() && vm_path.is_dir() {
            fs::remove_dir_all(vm_path)?;
        }
        let configs_path = vsidlc_common_cli.output_path.join("configs");
        if configs_path.exists() && configs_path.is_dir() {
            fs::remove_dir_all(configs_path)?;
        }
        let readme_path = vsidlc_common_cli.output_path.join("README.md");
        if readme_path.exists() && readme_path.is_file() {
            fs::remove_file(readme_path)?;
        }
    }

    if vsidlc_common_cli.purge && cli.services {
        let services_path = vsidlc_common_cli.output_path.join(rust::SERVICES_DIR);
        if services_path.exists() && services_path.is_dir() {
            fs::remove_dir_all(services_path)?;
        }
    }
    Ok(())
}

/// Explains a given error code by printing its documentation.
///
/// If the `less` command is available, the documentation is piped to it for better readability.
///
/// # Arguments
///
/// * `code` - The error code to explain, e.g., "E102".
///
/// # Returns
///
/// * `Ok(())` - If the explanation is successfully printed.
/// * `Err(anyhow::Error)` - If the error code is unknown.
fn explain(code: &str) -> anyhow::Result<()> {
    let doc = match get_explanation_doc(code) {
        Some(d) => d,
        None => {
            // If get_explanation_doc returns None, we bail out of the explain function immediately.
            anyhow::bail!(
                "Unknown error code: {code}. Please provide a valid error code, e.g. E102."
            );
        }
    };

    if is_less_available() {
        let mut child =
            Command::new("less").stdin(Stdio::piped()).spawn().expect("Failed to spawn less");
        let stdin = child.stdin.as_mut().expect("Failed to open stdin");
        stdin.write_all(doc.as_bytes()).expect("Failed to write to stdin");
        child.wait().expect("less exited with error");
    } else {
        println!("{doc}");
    }
    Ok(())
}

/// Checks if the `less` command is available on the system.
///
/// # Returns
///
/// * `true` - If the `less` command is available.
/// * `false` - Otherwise.
fn is_less_available() -> bool {
    Command::new("which")
        .arg("less")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Executes the VSIDLC (Vehicle Service Interface Description Language
/// Compiler) with the provided command-line arguments.
///
/// This function performs the following steps creates a [VsidlcCommonCli]
/// struct from the parsed [Cli] arguments. This is required to create a
/// symbol table from the input catalog. When the [SymbolTable] is created
/// this is used to generate rust code.
///
/// # Arguments
///
/// *   `cli` - The `Cli` struct containing the command-line arguments.
///
/// # Returns
///
/// *   `Ok(())` - If the VSIDLC execution completes successfully.
/// *   `Err(anyhow::Error)` - If an error occurs during any of the steps, such
///     as catalog parsing, symbol table creation, or middleware generation.
pub fn execute(cli: Cli) -> anyhow::Result<()> {
    if let Some(code) = &cli.explain {
        return explain(code);
    }

    if cli.lsp {
        return lsp::lsp_server_start(cli);
    }

    if cli.recursive.is_some() {
        return recursive_execute(cli);
    }

    run_compiler(cli)
}

fn run_compiler(cli: Cli) -> anyhow::Result<()> {
    let catalog_path: PathBuf = cli.catalog_path.clone().unwrap_or_default();
    eprintln!("Parsing catalog from folder '{}'.", &catalog_path.display());

    let vsidlc_common_cli = VsidlcCommonCli::from(cli.clone());
    let catalog_result = if cli.no_pest {
        vsidlc_common_cli.create_catalog_with_warnings(None)
    } else {
        vsidlc_common_cli.create_catalog_using_pest_with_warnings(None)
    };

    let (catalog, warnings) = match catalog_result {
        Ok(c) => c,
        Err(e) => {
            // We distinguish between two types of failures during catalog creation:
            // 1. Language Errors (`DetailedError`): Parsing issues that carry source location
            //    information (spans and file paths).
            // 2. System Errors (everything else): I/O issues, missing files, etc. where no Span
            //    exists
            //
            // If we have a `DetailedError`, we ensure that the errors are presented to the
            // user with the same high-quality, colorized output (including code snippets and
            // pointers) as the context condition errors that happen later in the process.
            if let Some(detailed) = e.downcast_ref::<DetailedError>() {
                let mut findings = FindingCollector::default();
                findings.error(
                    FindingId::ParserError,
                    detailed.message.clone(),
                    None,
                    vec![detailed.file_path.as_ref().map(|p| vsidl_v1::span::Span {
                        file_path: p.to_string_lossy().to_string(),
                        start: detailed.span.map(|s| s.0 as u32).unwrap_or(0),
                        end: detailed.span.map(|s| s.1 as u32).unwrap_or(0),
                        ..Default::default()
                    })],
                );
                findings.print_findings();
                return findings.error_summary();
            }
            if let Some(multiple_detailed) =
                e.downcast_ref::<vsidl_v1_parser::MultipleDetailedErrors>()
            {
                let mut findings = FindingCollector::default();
                for detailed in &multiple_detailed.0 {
                    findings.error(
                        FindingId::ParserError,
                        detailed.message.clone(),
                        None,
                        vec![detailed.file_path.as_ref().map(|p| vsidl_v1::span::Span {
                            file_path: p.to_string_lossy().to_string(),
                            start: detailed.span.map(|s| s.0 as u32).unwrap_or(0),
                            end: detailed.span.map(|s| s.1 as u32).unwrap_or(0),
                            ..Default::default()
                        })],
                    );
                }
                findings.print_findings();
                return findings.error_summary();
            }
            // For other errors, we fall back to generic error propagation via `anyhow`.
            return Err(e);
        }
    };

    if !warnings.is_empty() {
        let mut findings = FindingCollector::default();
        for warning in &warnings {
            findings.warn(
                FindingId::ParserError,
                warning.message.clone(),
                None,
                vec![warning.file_path.as_ref().map(|p| vsidl_v1::span::Span {
                    file_path: p.to_string_lossy().to_string(),
                    start: warning.span.map(|s| s.0 as u32).unwrap_or(0),
                    end: warning.span.map(|s| s.1 as u32).unwrap_or(0),
                    ..Default::default()
                })],
            );
        }
        findings.print_findings();
    }

    let mut symbol_table = vsidlc_common_cli.create_symbol_table_from_catalog(&catalog)?;
    let filegroups = get_catalog_android_bp(&catalog_path, &catalog.android_bp_files);

    if cli.save_symbol_table {
        let mut symbol_table_path = vsidlc_common_cli.output_path.clone();
        symbol_table_path.push("symbol_table.json");
        eprintln!("Saving symbol table to '{}'.", symbol_table_path.display());
        let json = serde_json::to_string_pretty(&symbol_table)?;
        fs::create_dir_all(&vsidlc_common_cli.output_path)?;
        fs::write(symbol_table_path, json)?;
    }

    if let Some(load_symbol_table_path) = &cli.load_symbol_table {
        eprintln!("Loading symbol table from '{}'.", load_symbol_table_path.display());
        let json = fs::read_to_string(load_symbol_table_path)?;
        symbol_table = serde_json::from_str(&json)?;
    }

    generate(symbol_table, catalog, &vsidlc_common_cli, cli, filegroups)
}

fn recursive_execute(cli: Cli) -> anyhow::Result<()> {
    let raw_path = cli.recursive.as_ref().expect("recursive_execute called without recursive flag");

    let root = if raw_path.is_absolute() {
        raw_path.clone()
    } else {
        std::env::current_dir()?.join(raw_path)
    };

    let root = root
        .canonicalize()
        .map_err(|e| anyhow::anyhow!("Failed to resolve recursive root path {:?}: {}", root, e))?;

    println!("Scanning for catalogs under {:?}", root);
    let catalogs = WalkDir::new(root)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| !is_build_output_dir(e))
        .flatten()
        .filter(is_catalog_config_file)
        .filter(is_file)
        .filter(|entry| is_in_git_repo(entry.path()))
        .map(|entry| entry.into_path())
        .collect::<Vec<_>>();

    println!("Found {} catalogs to process.", catalogs.len());

    let mut failures = Vec::new();
    for catalog_config_path in catalogs {
        let catalog_root_path = catalog_config_path.parent().unwrap();

        let result = (|| -> anyhow::Result<()> {
            let catalog_config = get_catalog_config(&catalog_config_path)?;

            if let Some(output_path) = &catalog_config.output_path {
                let mut sub_cli = cli.clone();
                sub_cli.recursive = None;
                sub_cli.catalog_path = Some(catalog_root_path.to_path_buf());
                sub_cli.output_path = Some(catalog_root_path.join(output_path));
                sub_cli.dependency_catalog_path = catalog_config
                    .dependency_catalog_paths
                    .iter()
                    .map(|p| catalog_root_path.join(p))
                    .collect();

                if let Some(args_str) = &catalog_config.vsidlc_gen_args {
                    apply_vsidlc_gen_args(&mut sub_cli, args_str)?;
                }

                println!(">>> Regenerating catalog at {:?}", catalog_root_path);
                run_compiler(sub_cli)?;
            }
            Ok(())
        })();

        if let Err(e) = result {
            eprintln!("Error: Failed to process catalog at {:?}: {}", catalog_root_path, e);
            failures.push(catalog_root_path.to_path_buf());
        }
    }

    if !failures.is_empty() {
        eprintln!("\nRecursive execution finished with errors in the following catalogs:");
        for path in &failures {
            eprintln!("  - {}", path.display());
        }
        anyhow::bail!("Recursive execution failed for {} catalogs.", failures.len());
    }

    Ok(())
}

fn is_file(entry: &DirEntry) -> bool {
    entry.file_type().is_file()
}

fn is_catalog_config_file(entry: &DirEntry) -> bool {
    entry.file_name().to_str().unwrap_or_default() == "CATALOG_UPDATE"
}

fn is_build_output_dir(entry: &DirEntry) -> bool {
    static OUT_DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    let out_dir = OUT_DIR.get_or_init(|| {
        std::env::var_os("OUT_DIR").map(|os_str| {
            let build_top = std::env::var("ANDROID_BUILD_TOP").unwrap_or_default();
            let p = PathBuf::from(build_top).join(os_str);
            // Canonicalize to ensure accurate comparison with WalkDir paths
            p.canonicalize().unwrap_or(p)
        })
    });

    out_dir.as_ref().is_some_and(|out_path| entry.path() == out_path)
}

fn is_in_git_repo(path: &Path) -> bool {
    let dir = if path.is_file() { path.parent().unwrap_or(path) } else { path };

    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--is-inside-work-tree"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn get_catalog_config(path: &Path) -> anyhow::Result<CatalogUpdate> {
    let content = fs::read_to_string(path)?;
    protobuf::text_format::parse_from_str::<CatalogUpdate>(&content)
        .map_err(|e| anyhow::anyhow!("Failed to parse CATALOG_UPDATE at {:?}: {}", path, e))
}

fn apply_vsidlc_gen_args(cli: &mut Cli, args_str: &str) -> anyhow::Result<()> {
    use clap::{CommandFactory, FromArgMatches, builder::Resettable};

    let args = args_str.split_whitespace();

    // To parse a partial argument string from CATALOG_UPDATE (e.g., just "--apex"),
    // we take the full Cli command definition and strip all constraints.
    //
    // 1. We remove 'required' and 'required_unless' to allow parsing a subset of flags.
    // 2. We clear 'default_value' so that fields NOT present in args_str aren't
    //    reset to their defaults during the update.
    // 3. We clear 'requires', 'conflicts_with', and 'overrides_with' to avoid validation
    //    errors against the existing (potentially incomplete) Cli state.
    // 4. We do not use 'ignore_errors(true)' so that typos (e.g., --apexx) are caught.
    let matches = Cli::command()
        .no_binary_name(true)
        .mut_args(|arg| {
            arg.required(false)
                .default_value(None)
                .default_missing_value(None)
                .required_unless_present(Resettable::Reset)
                .requires(Resettable::Reset)
                .conflicts_with(Resettable::Reset)
                .overrides_with(Resettable::Reset)
        })
        .try_get_matches_from(args)?;

    // Apply only the explicitly provided arguments to the existing Cli instance.
    cli.update_from_arg_matches(&matches)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn test_explain_known_error_code() {
        // GIVEN a valid error code
        let error_code = "E102";

        // WHEN explaining it
        let result = explain(error_code);

        // THEN explanation succeeds
        assert!(result.is_ok());

        // GIVEN a lowercase valid error code
        let error_code_lower = "e102";

        // WHEN explaining it
        let result_lower = explain(error_code_lower);

        // THEN explanation succeeds
        assert!(result_lower.is_ok());
    }

    #[test]
    fn test_explain_unknown_error_code() {
        // GIVEN an invalid error code
        let error_code = "UNKNOWN_ERROR_CODE";

        // WHEN explaining it
        let result = explain(error_code);

        // THEN explanation fails
        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err().to_string(),
            "Unknown error code: UNKNOWN_ERROR_CODE. Please provide a valid error code, e.g. E102."
        );
    }

    #[test]
    fn test_purge_output_directories() -> anyhow::Result<()> {
        use rust::{APEX_DIR, GENERATED_RS_SOURCES_DIR, SERVICES_DIR, VM_DIR};
        use std::fs;
        use tempfile::TempDir;

        // GIVEN an output directory with some files
        let temp_dir = TempDir::new()?;
        let output_path = temp_dir.path().to_path_buf();

        let gen_rs_path = output_path.join(GENERATED_RS_SOURCES_DIR);
        let apex_path = output_path.join(APEX_DIR);
        let vm_path = output_path.join(VM_DIR);
        let services_path = output_path.join(SERVICES_DIR);

        fs::create_dir_all(&gen_rs_path)?;
        fs::create_dir_all(&apex_path)?;
        fs::create_dir_all(&vm_path)?;
        fs::create_dir_all(&services_path)?;

        fs::write(gen_rs_path.join("file.rs"), "content")?;
        fs::write(apex_path.join("file.apex"), "content")?;
        fs::write(vm_path.join("file.textproto"), "content")?;
        fs::write(services_path.join("file.rs"), "content")?;

        let vsidlc_common_cli =
            VsidlcCommonCli { output_path: output_path.clone(), purge: true, ..Default::default() };

        let cli = Cli {
            purge: true,
            apex: true,
            services: true,
            ..Cli::parse_from(["vsidlc", "--catalog-path", ".", "--output-path", "."])
        };

        // WHEN purging
        purge_output_directories(&vsidlc_common_cli, &cli)?;

        // THEN directories are removed
        assert!(!gen_rs_path.exists());
        assert!(!apex_path.exists());
        assert!(!vm_path.exists());
        assert!(!services_path.exists());

        Ok(())
    }

    #[test]
    fn test_purge_output_directories_no_flags() -> anyhow::Result<()> {
        use rust::{APEX_DIR, GENERATED_RS_SOURCES_DIR, SERVICES_DIR, VM_DIR};
        use std::fs;
        use tempfile::TempDir;

        // GIVEN an output directory with some files
        let temp_dir = TempDir::new()?;
        let output_path = temp_dir.path().to_path_buf();

        let gen_rs_path = output_path.join(GENERATED_RS_SOURCES_DIR);
        let apex_path = output_path.join(APEX_DIR);
        let vm_path = output_path.join(VM_DIR);
        let services_path = output_path.join(SERVICES_DIR);

        fs::create_dir_all(&gen_rs_path)?;
        fs::create_dir_all(&apex_path)?;
        fs::create_dir_all(&vm_path)?;
        fs::create_dir_all(&services_path)?;

        let vsidlc_common_cli =
            VsidlcCommonCli { output_path: output_path.clone(), purge: true, ..Default::default() };

        let cli = Cli {
            purge: true,
            apex: false,
            services: false,
            ..Cli::parse_from(["vsidlc", "--catalog-path", ".", "--output-path", "."])
        };

        // WHEN purging
        purge_output_directories(&vsidlc_common_cli, &cli)?;

        // THEN only gen_rs is removed
        assert!(!gen_rs_path.exists());
        assert!(apex_path.exists());
        assert!(vm_path.exists());
        assert!(services_path.exists());

        Ok(())
    }

    use tempfile::TempDir;

    /// Mutex to serialize tests that modify the process-wide Current Working Directory (CWD).
    /// Used by `test_recursive_execute_finds_catalogs` and `test_recursive_execute_relative_path`.
    static CWD_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn test_recursive_execute_finds_catalogs() -> anyhow::Result<()> {
        use std::fs;

        let _lock = CWD_MUTEX.lock().unwrap();

        // GIVEN a root directory with two catalogs
        let temp_dir = TempDir::new()?;
        let root_path = temp_dir.path().canonicalize()?;

        // Mock ANDROID_BUILD_TOP to point to our temp dir
        let old_build_top = std::env::var("ANDROID_BUILD_TOP");
        std::env::set_var("ANDROID_BUILD_TOP", &root_path);

        // Catalog 1
        let catalog1_path = root_path.join("catalog1");
        fs::create_dir(&catalog1_path)?;
        fs::write(catalog1_path.join("CATALOG_UPDATE"), "output_path: \"gen\"\n")?;
        fs::write(catalog1_path.join("test.vsidl"), "package: \"test1\"\n")?;

        // Catalog 2
        let catalog2_path = root_path.join("catalog2");
        fs::create_dir(&catalog2_path)?;
        fs::write(catalog2_path.join("CATALOG_UPDATE"), "output_path: \"gen\"\n")?;
        fs::write(catalog2_path.join("test.vsidl"), "package: \"test2\"\n")?;

        // Initialize git repo so is_in_git_repo works
        Command::new("git").arg("init").current_dir(&root_path).output()?;

        let old_cwd = std::env::current_dir()?;
        std::env::set_current_dir(&root_path)?;

        let cli = Cli {
            recursive: Some(PathBuf::from(".")),
            no_genrule: true,
            ..Cli::parse_from(["vsidlc", "--catalog-path", ".", "--output-path", "."])
        };

        // WHEN executing recursively
        let result = execute(cli);

        // Restore env and cwd
        let _ = std::env::set_current_dir(old_cwd);
        match old_build_top {
            Ok(val) => std::env::set_var("ANDROID_BUILD_TOP", val),
            Err(_) => std::env::remove_var("ANDROID_BUILD_TOP"),
        }

        result?;

        Ok(())
    }

    #[test]
    fn test_recursive_execute_relative_path() -> anyhow::Result<()> {
        use std::fs;

        let _lock = CWD_MUTEX.lock().unwrap();

        // GIVEN a root directory with a catalog in a subdirectory
        let temp_dir = TempDir::new()?;
        let root_path = temp_dir.path().canonicalize()?;

        // Catalog
        let sub_dir = root_path.join("sub");
        let catalog_path = sub_dir.join("mycatalog");
        fs::create_dir_all(&catalog_path)?;
        fs::write(catalog_path.join("CATALOG_UPDATE"), "output_path: \"gen\"\n")?;
        fs::write(catalog_path.join("test.vsidl"), "package: \"test\"\n")?;

        // Initialize git repo
        Command::new("git").arg("init").current_dir(&root_path).output()?;

        let old_cwd = std::env::current_dir()?;
        std::env::set_current_dir(&root_path)?;

        let cli = Cli {
            recursive: Some(PathBuf::from("sub")),
            no_genrule: true,
            ..Cli::parse_from(["vsidlc", "--catalog-path", ".", "--output-path", "."])
        };

        // WHEN executing recursively with relative path "sub"
        let result = execute(cli);

        // Restore env and cwd
        let _ = std::env::set_current_dir(old_cwd);

        result?;

        Ok(())
    }

    #[test]
    fn test_recursive_execute_continues_on_failure() -> anyhow::Result<()> {
        use std::fs;

        let _lock = CWD_MUTEX.lock().unwrap();

        // GIVEN a root directory with three catalogs, one of which is invalid
        let temp_dir = TempDir::new()?;
        let root_path = temp_dir.path().canonicalize()?;

        // Mock ANDROID_BUILD_TOP to point to our temp dir
        let old_build_top = std::env::var("ANDROID_BUILD_TOP");
        std::env::set_var("ANDROID_BUILD_TOP", &root_path);

        // Catalog 1: Valid
        let catalog1_path = root_path.join("catalog1");
        fs::create_dir(&catalog1_path)?;
        fs::write(catalog1_path.join("CATALOG_UPDATE"), "output_path: \"gen\"\n")?;
        fs::write(catalog1_path.join("test.vsidl"), "package: \"test1\"\n")?;

        // Catalog 2: Invalid (malformed CATALOG_UPDATE)
        let catalog2_path = root_path.join("catalog2");
        fs::create_dir(&catalog2_path)?;
        fs::write(catalog2_path.join("CATALOG_UPDATE"), "malformed: protobuf\n")?;

        // Catalog 3: Valid
        let catalog3_path = root_path.join("catalog3");
        fs::create_dir(&catalog3_path)?;
        fs::write(catalog3_path.join("CATALOG_UPDATE"), "output_path: \"gen\"\n")?;
        fs::write(catalog3_path.join("test.vsidl"), "package: \"test3\"\n")?;

        // Initialize git repo
        Command::new("git").arg("init").current_dir(&root_path).output()?;

        let old_cwd = std::env::current_dir()?;
        std::env::set_current_dir(&root_path)?;

        let cli = Cli {
            recursive: Some(PathBuf::from(".")),
            no_genrule: true,
            ..Cli::parse_from(["vsidlc", "--catalog-path", ".", "--output-path", "."])
        };

        // WHEN executing recursively
        let result = execute(cli);

        // Restore env and cwd
        let _ = std::env::set_current_dir(old_cwd);
        match old_build_top {
            Ok(val) => std::env::set_var("ANDROID_BUILD_TOP", val),
            Err(_) => std::env::remove_var("ANDROID_BUILD_TOP"),
        }

        // THEN it fails overall
        assert!(result.is_err());
        let err_msg = result.unwrap_err().to_string();
        assert!(err_msg.contains("Recursive execution failed for 1 catalogs"));

        // AND it processed the valid catalogs (gen directories created)
        assert!(catalog1_path.join("gen").exists());
        assert!(catalog3_path.join("gen").exists());

        Ok(())
    }

    #[test]
    fn test_apply_vsidlc_gen_args_all() -> anyhow::Result<()> {
        // GIVEN a Cli instance
        let mut cli = Cli::parse_from(["vsidlc", "--catalog-path", ".", "--output-path", "."]);
        cli.apex = false;
        cli.services = false;
        cli.target_api = "latest".to_string();
        cli.ignore = vec!["E100".to_string()];

        // WHEN applying multiple arguments, including complex types
        apply_vsidlc_gen_args(
            &mut cli,
            "--apex --services --target-api pdk29 --ignore E101 --rust-formatter pretty-please",
        )?;

        // THEN all arguments are applied
        assert!(cli.apex);
        assert!(cli.services);
        assert_eq!(cli.target_api, "pdk29");
        assert_eq!(cli.ignore, vec!["E101".to_string()]);
        assert_eq!(format!("{:?}", cli.rust_formatter), "PrettyPlease");
        Ok(())
    }

    #[test]
    fn test_apply_vsidlc_gen_args_typo() -> anyhow::Result<()> {
        // GIVEN a Cli instance
        let mut cli = Cli::parse_from(["vsidlc", "--catalog-path", ".", "--output-path", "."]);

        // WHEN applying arguments with a typo
        let result = apply_vsidlc_gen_args(&mut cli, "--apexx");

        // THEN it fails with an error message about the unknown argument
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("unexpected argument '--apexx'"));
        Ok(())
    }

    #[test]
    fn test_apply_vsidlc_gen_args_preserves_existing_values() -> anyhow::Result<()> {
        // GIVEN a Cli instance with a non-default rust-formatter
        let mut cli = Cli::parse_from([
            "vsidlc",
            "--catalog-path",
            ".",
            "--output-path",
            ".",
            "--rust-formatter",
            "none",
        ]);
        assert_eq!(format!("{:?}", cli.rust_formatter), "None");

        // WHEN applying some other arguments (e.g., --apex)
        apply_vsidlc_gen_args(&mut cli, "--apex")?;

        // THEN apex is set
        assert!(cli.apex);
        // AND rust-formatter is PRESERVED (this currently fails because it's overwritten by default)
        assert_eq!(format!("{:?}", cli.rust_formatter), "None");
        Ok(())
    }
}
