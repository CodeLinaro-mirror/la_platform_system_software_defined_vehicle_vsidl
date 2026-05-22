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

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use vsidl_v1_parser::{
    DetailedError, FindingCollector, FindingId, SymbolTable, get_explanation_doc,
};
use vsidlc_cli::VsidlcCommonCli;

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
    vsidlc_common_cli: &VsidlcCommonCli,
    cli: Cli,
    filegroups: AndroidBpFileGroups,
) -> anyhow::Result<()> {
    purge_output_directories(vsidlc_common_cli, &cli)?;

    rust::generate_middleware(symbol_table, &cli, filegroups)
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

    let catalog_path: PathBuf = cli.catalog_path.clone().unwrap_or_default();
    eprintln!("Parsing catalog from folder '{}'.", &catalog_path.display());

    let vsidlc_common_cli = VsidlcCommonCli::from(cli.clone());
    let catalog_result = if cli.no_pest {
        vsidlc_common_cli.create_catalog(None)
    } else {
        vsidlc_common_cli.create_catalog_using_pest(None)
    };

    let catalog = match catalog_result {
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
            // For other errors, we fall back to generic error propagation via `anyhow`.
            return Err(e);
        }
    };

    let symbol_table = vsidlc_common_cli.create_symbol_table_from_catalog(&catalog)?;

    generate(
        symbol_table,
        &vsidlc_common_cli,
        cli,
        get_catalog_android_bp(&catalog_path, &catalog.android_bp_files),
    )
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
}
