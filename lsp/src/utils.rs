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

use crate::catalog_context::CatalogContext;
use lsp_types::{Location, Position, Range, Url};
use protobuf::text_format;
use regenerator_proto::catalog::Catalog as CatalogUpdate;
use std::cmp::max;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use vsidl_v1::span::Span;
use vsidl_v1_parser::file_provider::FileProvider;
use vsidl_v1_parser::{Catalog, SymbolTable, TargetApi, offset_to_line_col};
use vsidlc_cli::Cli;

/// Resolves the symbol table for a given URI.
///
/// It determines the context based on the URI and retrieves the corresponding symbol table.
/// If no context is found, it inserts a new default context and returns its symbol table.
pub(crate) fn get_symbol_table_for_file<'a>(
    uri: &Url,
    cli: &Cli,
    contexts: &'a mut HashMap<PathBuf, CatalogContext>,
) -> &'a SymbolTable {
    let (context_key, context_cli) = if let Ok(path) = uri.to_file_path() {
        resolve_context(&path, cli)
    } else {
        (PathBuf::default(), cli.clone())
    };

    let context = contexts.entry(context_key).or_insert_with(|| {
        let mut symbol_table = SymbolTable::default();
        match context_cli.target_api.as_str() {
            "latest" => symbol_table.set_target_api(vsidl_v1_parser::TargetApi::Latest),
            "26q2" => symbol_table.set_target_api(vsidl_v1_parser::TargetApi::Android26Q2),
            _ => symbol_table.set_target_api(vsidl_v1_parser::TargetApi::Pdk29),
        }
        CatalogContext {
            cli: context_cli,
            symbol_table,
            catalog: Catalog::new(),
            last_valid_symbol_table: None,
            active_findings: HashMap::new(),
            shadow_workspace: None,
            recovered_syntax_errors: HashMap::new(),
        }
    });

    context.last_valid_symbol_table.as_ref().unwrap_or(&context.symbol_table)
}

/// Converts a 0-based (LSP) Position to a 1-based index Position (Pest).
pub(crate) fn convert_position_0_based_to_1_based_index(mut position: Position) -> Position {
    position.line += 1;
    position.character += 1;
    position
}

/// Converts a 1-based (Pest) Position to a 0-based index Position (LSP).
pub(crate) fn convert_line_col_1_based_to_0_based_index((line, col): (usize, usize)) -> (u32, u32) {
    ((max(line, 1) - 1) as u32, (max(col, 1) - 1) as u32)
}

pub(crate) fn location_from_span<F: FileProvider>(
    file_provider: &F,
    span: Span,
) -> Option<Location> {
    let uri = Url::from_file_path(&span.file_path).ok()?;

    // Calculate start position
    let line_col: (usize, usize) =
        offset_to_line_col(file_provider, &span.file_path, span.start as usize).ok()?;
    let (line, character) = convert_line_col_1_based_to_0_based_index(line_col);
    let start_position = Position { line, character };

    // Calculate end position
    let line_col: (usize, usize) =
        offset_to_line_col(file_provider, &span.file_path, span.end as usize).ok()?;
    let (line, character) = convert_line_col_1_based_to_0_based_index(line_col);
    let end_position = Position { line, character };

    let range = Range { start: start_position, end: end_position };
    Some(Location { uri, range })
}

/// Resolves the catalog context (root path and CLI configuration) for a given file path.
///
/// It attempts to find a `CATALOG_UPDATE` file in the current directory or parent directories.
/// - If found, it parses the file for dependency paths and uses the directory containing
///   `CATALOG_UPDATE` as the catalog root.
/// - If not found, it falls back to using the file's parent directory as the catalog root.
///
/// # Arguments
/// * `path` - The path of the file being edited/opened.
/// * `default_cli` - The default CLI configuration to clone and modify.
///
/// # Returns
/// * `(PathBuf, Cli)` - A tuple containing the resolved catalog root path and the modified CLI configuration.
pub(crate) fn resolve_context(path: &Path, default_cli: &Cli) -> (PathBuf, Cli) {
    let default_target_api = match default_cli.target_api.as_str() {
        "latest" => TargetApi::Latest,
        "26q2" => TargetApi::Android26Q2,
        _ => TargetApi::Pdk29,
    };

    let (mut root, deps, target_api) =
        if let Some((root, deps, maybe_target_api)) = find_catalog_configuration(path) {
            eprintln!("Using catalog configuration from {:?} for file {:?}", root, path);
            let target_api = if let Some(api) = maybe_target_api {
                eprintln!("Target API version from CATALOG_UPDATE ({:?}) takes precedence", api);
                api
            } else {
                default_target_api
            };
            (root, deps, target_api)
        } else {
            let root = if path.is_dir() {
                path.to_path_buf()
            } else {
                path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
            };
            eprintln!("No CATALOG_UPDATE found. Using file directory as catalog root: {:?}", root);
            (root, default_cli.dependency_catalog_path.clone(), default_target_api)
        };

    // Try to canonicalize root to avoid redundant contexts
    if let Ok(canonical) = std::fs::canonicalize(&root) {
        root = canonical;
    }

    let mut c = default_cli.clone();
    c.catalog_path = Some(root.clone());
    c.dependency_catalog_path = deps;
    c.target_api = match target_api {
        TargetApi::Latest => "latest".to_string(),
        TargetApi::Android26Q2 => "26q2".to_string(),
        _ => "pdk29".to_string(),
    };
    (root, c)
}

/// Searches for "CATALOG_UPDATE" in the current directory and parent directories.
/// If found, parses it to extract the catalog root (the directory containing CATALOG_UPDATE),
/// any dependency catalog paths defined within it, and the TargetApi used by the Catalog.
///
/// # Arguments
/// * `start_path` - The path to start searching from (usually the active file).
///
/// # Returns
/// * `Some((catalog_root, dependency_paths, Option<TargetApi>))` if found.
/// * `None` if not found.
fn find_catalog_configuration(
    start_path: &Path,
) -> Option<(PathBuf, Vec<PathBuf>, Option<TargetApi>)> {
    let mut current_dir = if start_path.is_dir() {
        start_path.to_path_buf()
    } else {
        start_path.parent().map(|p| p.to_path_buf())?
    };

    // \s+ matches one or more whitespace characters
    // Clippy requires this to be outside the loop
    let latest_re =
        regex::Regex::new(r#"--target-api[\s=]+latest($|[\s"'])"#).expect("Regex should be valid");
    let a26q2_re =
        regex::Regex::new(r#"--target-api[\s=]+26q2($|[\s"'])"#).expect("Regex should be valid");
    let pdk29_re =
        regex::Regex::new(r#"--target-api[\s=]+pdk29($|[\s"'])"#).expect("Regex should be valid");

    loop {
        let candidate = current_dir.join("CATALOG_UPDATE");
        if candidate.exists() && candidate.is_file() {
            eprintln!("Found CATALOG_UPDATE at {:?}", candidate);
            // Parse the file
            let content = match std::fs::read_to_string(&candidate) {
                Ok(content) => content,
                Err(e) => {
                    eprintln!("Failed to read catalog config {:?}: {}", candidate, e);
                    return None;
                }
            };
            let catalog_update = text_format::parse_from_str::<CatalogUpdate>(content.as_str())
                .unwrap_or_else(|_| {
                    eprintln!("Failed to parse catalog config: {candidate:#?}");
                    CatalogUpdate::new()
                });
            let dependency_paths = catalog_update
                .dependency_catalog_paths
                .into_iter()
                .map(|dep| current_dir.join(dep))
                .collect();
            let target_api = if let Some(args) = catalog_update.vsidlc_gen_args.as_deref() {
                if latest_re.is_match(args) {
                    Some(TargetApi::Latest)
                } else if a26q2_re.is_match(args) {
                    Some(TargetApi::Android26Q2)
                } else if pdk29_re.is_match(args) {
                    Some(TargetApi::Pdk29)
                } else {
                    None
                }
            } else {
                None
            };
            return Some((current_dir, dependency_paths, target_api));
        }

        if let Some(parent) = current_dir.parent() {
            current_dir = parent.to_path_buf();
        } else {
            break;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_resolve_context_respects_cli_target_api_when_no_catalog_update() {
        // GIVEN a CLI with target_api="latest"
        let cli = Cli::parse_from(["vsidlc", "--lsp", "--target-api", "latest"]);

        // GIVEN a temporary directory without CATALOG_UPDATE
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path().join("test.vsidl");

        // WHEN resolving context
        let (_root, resolved_cli) = resolve_context(&path, &cli);

        // THEN the resolved CLI should have target_api="latest"
        assert_eq!(resolved_cli.target_api, "latest");
    }

    #[test]
    fn test_resolve_context_respects_catalog_update_latest() {
        // GIVEN a CLI with target_api="pdk29" (different from what we want in CATALOG_UPDATE)
        let cli = Cli::parse_from(["vsidlc", "--lsp", "--target-api", "pdk29"]);

        // GIVEN a temporary directory with CATALOG_UPDATE that specifies latest
        let temp_dir = TempDir::new().unwrap();
        let catalog_update_path = temp_dir.path().join("CATALOG_UPDATE");
        fs::write(catalog_update_path, "vsidlc_gen_args: \"--target-api latest\"").unwrap();
        let path = temp_dir.path().join("test.vsidl");

        // WHEN resolving context
        let (_root, resolved_cli) = resolve_context(&path, &cli);

        // THEN the resolved CLI should have target_api="latest"
        assert_eq!(resolved_cli.target_api, "latest");
    }

    #[test]
    fn test_resolve_context_does_not_match_latest_prefix() {
        // GIVEN a CLI with target_api="pdk29"
        let cli = Cli::parse_from(["vsidlc", "--lsp", "--target-api", "pdk29"]);

        // GIVEN a temporary directory with CATALOG_UPDATE that specifies latest-v2
        let temp_dir = TempDir::new().unwrap();
        let catalog_update_path = temp_dir.path().join("CATALOG_UPDATE");
        fs::write(catalog_update_path, "vsidlc_gen_args: \"--target-api latest-v2\"").unwrap();
        let path = temp_dir.path().join("test.vsidl");

        // WHEN resolving context
        let (_root, resolved_cli) = resolve_context(&path, &cli);

        // THEN the resolved CLI should have target_api="pdk29" (because latest-v2 should NOT match latest)
        assert_eq!(resolved_cli.target_api, "pdk29");
    }

    #[test]
    fn test_resolve_context_matches_quoted_latest() {
        // GIVEN a CLI with target_api="pdk29"
        let cli = Cli::parse_from(["vsidlc", "--lsp", "--target-api", "pdk29"]);

        // GIVEN a temporary directory with CATALOG_UPDATE that specifies latest inside quotes
        // Note: The protobuf parser will unquote the string, but we want to test if our regex
        // handles a trailing quote if it were somehow present or if another quote is used.
        // Actually, if we want to test the regex boundary specifically, we can mock the behavior.
        // Since find_catalog_configuration reads the file and parses it, we'll write a file
        // that results in a string with a quote if possible, but vsidlc_gen_args is a string field.
        // If the textproto is: vsidlc_gen_args: "--target-api latest\""
        // The parsed string will be: --target-api latest"
        let temp_dir = TempDir::new().unwrap();
        let catalog_update_path = temp_dir.path().join("CATALOG_UPDATE");
        fs::write(catalog_update_path, "vsidlc_gen_args: \"--target-api latest\\\"\"").unwrap();
        let path = temp_dir.path().join("test.vsidl");

        // WHEN resolving context
        let (_root, resolved_cli) = resolve_context(&path, &cli);

        // THEN the resolved CLI should have target_api="latest" (because we allow trailing quote)
        assert_eq!(resolved_cli.target_api, "latest");
    }

    #[test]
    fn test_resolve_context_respects_cli_target_api_when_catalog_update_is_empty() {
        // GIVEN a CLI with target_api="latest"
        let cli = Cli::parse_from(["vsidlc", "--lsp", "--target-api", "latest"]);

        // GIVEN a temporary directory with an empty CATALOG_UPDATE
        let temp_dir = TempDir::new().unwrap();
        let catalog_update_path = temp_dir.path().join("CATALOG_UPDATE");
        fs::write(catalog_update_path, "dependency_catalog_paths: []").unwrap();
        let path = temp_dir.path().join("test.vsidl");

        // WHEN resolving context
        let (_root, resolved_cli) = resolve_context(&path, &cli);

        // THEN the resolved CLI should have target_api="latest"
        assert_eq!(resolved_cli.target_api, "latest");
    }
}
