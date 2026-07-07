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
//! The module compiles VSIDL catalog and its dependencies into in-memory objects.

use crate::file_provider::FileProvider;
use anyhow::anyhow;
use anyhow::bail;
use protobuf::descriptor::FileDescriptorProto;
use protobuf::text_format;
use protobuf_parse::Parser as ProtobufParser;
use regenerator_proto::catalog::Catalog as CatalogUpdate;
use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};
use vsidl_v1::syntax::VsidlEntry;
use walkdir::WalkDir;

use crate::android_bp::{
    extract_android_bp_filegroup, extract_android_bp_info, proto_file_to_metadata,
};
use pest::Parser;
use vsidl_v1_pest_parser::{
    DetailedError, converter,
    vsidl_parser::{Rule, VsidlParser},
};
use vsidl_v1_types::AndroidBpFile;
pub use vsidl_v1_types::{Catalog, ProtoBuildTargetMetadata};

/// Recursively finds all files within a directory that have a specific extension.
///
/// # Parameters
///
/// * `path` - The directory path to search within.
/// * `target_extension` - The desired file extension (e.g., "proto", "vsidl"). Must not be empty.
///
/// # Returns
///
/// A `Result` containing a vector of [PathBuf] for each file found with the matching extension,
/// or an error if the path is not a directory or the extension is empty.
///
/// # Errors
///
/// * If `target_extension` is empty.
/// * If there are issues accessing the file system during the walk (e.g., permission errors).
fn list_files_with_extension<F: FileProvider>(
    file_provider: &F,
    path: &Path,
    target_extension: &str,
) -> anyhow::Result<Vec<PathBuf>> {
    file_provider.list_files_with_extension(path, target_extension)
}

/// Reads and parses all `.vsidl` files found within the specified directory.
///
/// # Parameters
///
/// * `path` - The directory path containing the `.vsidl` files.
///
/// # Returns
///
/// A vector of tuples. Each tuple consists of:
///   - The canonical path of the `.vsidl` file.
///   - The parsed [VsidlEntry] object representing the content of the file.
///
/// # Errors
///
/// * If any file listed by [list_files_with_extension] cannot be read.
/// * If the text content of a `.vsidl` file cannot be parsed into a [VsidlEntry]
///   (e.g., due to syntax errors). The error message will include the file path.
fn read_vsidl_files<F: FileProvider>(
    file_provider: &F,
    path: &Path,
    visited_files: &mut HashSet<PathBuf>,
) -> anyhow::Result<Vec<(PathBuf, VsidlEntry)>> {
    const FILE_EXTENSION_VSIDL: &str = "vsidl";
    let mut contents = Vec::new();
    for file in list_files_with_extension(file_provider, path, FILE_EXTENSION_VSIDL)? {
        let canonical = file_provider.canonicalize(&file).unwrap_or_else(|_| file.clone());
        if !visited_files.insert(canonical.clone()) {
            continue;
        }
        let textproto = file_provider.read_to_string(&file)?;
        let entry = text_format::parse_from_str::<VsidlEntry>(&textproto).map_err(
            |e: text_format::ParseError| {
                anyhow!(file.to_str().unwrap().to_owned() + ": " + &e.to_string())
            },
        )?;
        contents.push((canonical, entry));
    }
    Ok(contents)
}

/// Reads and parses all `.vsidl` files found within the specified directory using Pest.
///
/// # Parameters
///
/// * `path` - The directory path containing the `.vsidl` files.
///
/// # Returns
///
/// A vector of tuples. Each tuple consists of:
///   - The canonical path of the `.vsidl` file.
///   - The parsed [VsidlEntry] object representing the content of the file.
///
/// # Errors
///
/// * If any file listed by [list_files_with_extension] cannot be read.
/// * If the text content of a `.vsidl` file cannot be parsed into a [VsidlEntry]
///   (e.g., due to syntax errors). The error message will include the file path.
fn read_vsidl_files_using_pest<F: FileProvider>(
    file_provider: &F,
    path: &Path,
    visited_files: &mut HashSet<PathBuf>,
) -> anyhow::Result<(Vec<(PathBuf, VsidlEntry)>, Vec<DetailedError>)> {
    const FILE_EXTENSION_VSIDL: &str = "vsidl";
    let mut contents = Vec::new();
    let mut all_warnings = Vec::new();
    for file in list_files_with_extension(file_provider, path, FILE_EXTENSION_VSIDL)? {
        let canonical = file_provider.canonicalize(&file).unwrap_or_else(|_| file.clone());
        if !visited_files.insert(canonical.clone()) {
            continue;
        }
        let vsidl_content = file_provider.read_to_string(&file)?;
        let parsed_file = VsidlParser::parse(Rule::vsidl_file, &vsidl_content);
        if parsed_file.is_err() {
            return Err(parsed_file
                .clone()
                .err()
                .unwrap()
                .with_path(file.to_str().unwrap())
                .into());
        }
        let mut pairs = parsed_file.unwrap();
        let file_pair = pairs.next().ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Unexpected empty parser result".to_string(),
                file_path: Some(file.to_path_buf()),
                span: None,
            })
        })?;

        let mut warnings = vsidl_v1_pest_parser::vsidl_parser::validate_no_duplicates(
            file_pair.clone(),
            file.to_str().unwrap(),
        );

        let vsidl_entry = converter::convert_to_vsidl_entry(file_pair, file.to_str().unwrap())
            .map_err(|e| {
                if let Some(mut detailed) = e.downcast_ref::<DetailedError>().cloned() {
                    detailed.file_path = Some(file.to_path_buf());
                    anyhow::anyhow!(detailed)
                } else if let Some(multiple_detailed) =
                    e.downcast_ref::<vsidl_v1_pest_parser::MultipleDetailedErrors>().cloned()
                {
                    let mut updated_errors = multiple_detailed.0;
                    for err in &mut updated_errors {
                        err.file_path = Some(file.to_path_buf());
                    }
                    anyhow::anyhow!(vsidl_v1_pest_parser::MultipleDetailedErrors(updated_errors))
                } else {
                    anyhow::anyhow!(DetailedError {
                        message: e.to_string(),
                        file_path: Some(file.to_path_buf()),
                        span: None,
                    })
                }
            })?;
        all_warnings.append(&mut warnings);
        contents.push((canonical, vsidl_entry));
    }
    Ok((contents, all_warnings))
}

/// Reads and parses all `.proto` files found within the specified directory, using provided include paths.
///
/// It uses the `protobuf-parse` crate to handle proto parsing and dependency resolution.
///
/// # Parameters
///
/// * `path` - The directory path containing the `.proto` files.
/// * `includes` - A slice of paths to be used as include directories for the protobuf parser.
/// * `vsidl_syntax_path` - The path to the directory containing the VSIDL syntax definition protos (e.g., `annotations.proto`).
/// * `mpl` - A boolean flag indicating whether Multiple Protobuf Libraries (MPL) mode is enabled.
///   If true, metadata is initially generic and refined later. If false, it attempts
///   to find metadata from a single `Android.bp` in the `path`.
///
/// # Returns
///
/// A vector of tuples. Each tuple consists of:
///   - The determined [ProtoBuildTargetMetadata] for the proto file.
///   - The parsed [FileDescriptorProto] object representing the content of the file.
///
/// # Errors
///
/// * If `list_files_with_extension` fails.
/// * If the `protobuf_parse::Parser` fails to produce a file descriptor set.
/// * If `mpl` is false and [find_and_extract_proto_build_target_metadata] fails (e.g., no `Android.bp` found).
/// * If path canonicalization fails.

fn read_protobuf_files<F: FileProvider>(
    file_provider: &F,
    path: &Path,
    includes: &[&Path],
    vsidl_syntax_path: &Path,
    visited_files: &mut HashSet<PathBuf>,
) -> anyhow::Result<Vec<(ProtoBuildTargetMetadata, FileDescriptorProto)>> {
    const FILE_EXTENSION_PROTO: &str = "proto";

    let mut proto_files = list_files_with_extension(file_provider, path, FILE_EXTENSION_PROTO)?;
    if proto_files.is_empty() {
        return Ok(Vec::new());
    }

    proto_files.retain(|f| {
        let canonical = file_provider.canonicalize(f).unwrap_or_else(|_| f.clone());
        visited_files.insert(canonical)
    });

    if proto_files.is_empty() {
        return Ok(Vec::new());
    }

    let mut proto_parser = ProtobufParser::new();
    proto_parser.include(path);
    proto_parser.include(vsidl_syntax_path);
    proto_parser.includes(includes);
    let first_proto_file = proto_files.first().cloned();
    proto_parser.inputs(proto_files);

    let metadata = ProtoBuildTargetMetadata {
        folder: path.canonicalize().unwrap(),
        target_name: None,
        crate_name: None,
    };

    let descriptor_set = proto_parser.file_descriptor_set().map_err(|e| {
        anyhow::anyhow!(DetailedError {
            message: format!("Protobuf parser error: {:#}", e),
            file_path: first_proto_file,
            span: None,
        })
    })?;

    Ok(descriptor_set
        .file
        .into_iter()
        .map(|descriptor| (metadata.clone(), descriptor))
        .collect::<Vec<_>>())
}

/// Determines the default path to the directory containing VSIDL syntax definition proto files.
///
/// This function uses the `ANDROID_BUILD_TOP` environment variable to locate the standard
/// path within the Android source tree. As a fallback for testing environments (like sandboxes
/// where `ANDROID_BUILD_TOP` might not be set), it assumes the syntax files are present
/// in the current working directory (`.`).
///
/// # Returns
///
/// The [PathBuf] to the VSIDL syntax directory.
pub fn get_vsidl_syntax_default_path() -> anyhow::Result<PathBuf> {
    // Hack to enable sdv_core_vsidl_unit_vsidlc_golden_test and future tests running in sandboxes.
    // When a user run vsidlc, the assumption for now is that ANDROID_BUILD_TOP should always be set. This allows the correct
    // retrieval of VSIDL syntax protos. However tests run into a sandbox, therefore, for now, we copy the syntax proto definition manually into the sanbox.
    // This function assumes that if ANDROID_BUILD_TOP is not set, a test is running and the syntax definition is
    // available in the current folder.
    if let Some(android_build_top) = env::var_os("ANDROID_BUILD_TOP") {
        // User is running vsidlc
        Ok(PathBuf::from(android_build_top)
            .join("system/software_defined_vehicle/vsidl/language/src/protos/"))
    } else {
        // a test is running vsidlc
        Ok(PathBuf::from("."))
    }
}

/// Reads an `Android.bp` file and parses relevant build target information.
///
/// Extracts `rust_protobuf` target details (if `extract_protobuf_targets` is true)
/// and `filegroup` target details.
///
/// # Parameters
///
/// * `f` - The path to the `Android.bp` file.
/// * `extract_protobuf_targets` - If true, attempts to parse `rust_protobuf` targets.
///
/// # Returns
///
/// An [AndroidBpFile] struct containing the file path, content, and extracted target information.
///
/// # Panics
///
/// * If the file `f` cannot be read to a string.
/// * If parsing the `Android.bp` content fails (errors from `extract_...` functions are unwrapped).
fn android_bp_file_from_file<F: FileProvider>(
    file_provider: &F,
    f: &Path,
    extract_protobuf_targets: bool,
) -> AndroidBpFile {
    let android_content = file_provider.read_to_string(f).unwrap();
    let rust_protobuf_info = match extract_protobuf_targets {
        true => extract_android_bp_info(&android_content).unwrap(),
        false => Vec::new(),
    };
    let rust_filegroup_info = extract_android_bp_filegroup(&android_content).unwrap();
    AndroidBpFile {
        file_path: f.to_path_buf(),
        content: android_content,
        rust_protobuf_targets: rust_protobuf_info,
        filegroup_targets: rust_filegroup_info,
    }
}

/// Finds and parses all `Android.bp` files within a given directory and its subdirectories.
///
/// # Parameters
///
/// * `dir` - The root directory to search within.
///
/// # Returns
///
/// A vector of [AndroidBpFile] structs, one for each `Android.bp` file found.
/// Protobuf targets are extracted for each file found.
fn get_android_bp_files<F: FileProvider>(
    file_provider: &F,
    dir: &Path,
    visited_files: &mut HashSet<PathBuf>,
) -> Vec<AndroidBpFile> {
    WalkDir::new(dir)
        .sort_by_file_name()
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|f| {
            (f.file_type().is_file() || f.file_type().is_symlink())
                && f.file_name().to_string_lossy() == "Android.bp"
        })
        .filter_map(|e| {
            let path = e.into_path();
            let canonical = file_provider.canonicalize(&path).unwrap_or_else(|_| path.clone());
            if visited_files.insert(canonical) { Some(path) } else { None }
        })
        .map(|f| {
            android_bp_file_from_file(file_provider, &f, /* extract_protobuf_targets */ true)
        })
        .collect()
}

/// Searches for `Android.bp` files starting from a given path and traversing up through its parent directories.
///
/// # Parameters
///
/// * `path` - The starting path (file or directory).
///
/// # Returns
///
/// A vector of [PathBuf] objects, each representing the path to an `Android.bp` file found
/// in the starting directory or any of its ancestors. The order is from the starting path upwards.
fn find_ancestor_android_bps(path: &Path) -> Vec<PathBuf> {
    let mut current_path = path;
    let mut android_bp_paths = Vec::new();
    loop {
        if let Some(android_bp_path) = find_android_bp(current_path) {
            android_bp_paths.push(android_bp_path);
        }
        if let Some(parent) = current_path.parent() {
            current_path = parent;
        } else {
            break; // Reached the root
        }
    }
    android_bp_paths
}

/// Adds `Android.bp` files found in parent directories of the catalog and dependencies to the [Catalog].
///
/// This is used to find `filegroup` targets defined in ancestor `Android.bp` files, which
/// might be needed for resolving proto imports.
/// It avoids adding duplicate entries if an `Android.bp` file was already found directly within
/// a catalog or dependency directory.
///
/// # Parameters
///
/// * `catalog` - A mutable reference to the [Catalog] being built.
/// * `catalog_path` - The path to the main catalog directory.
/// * `dependencies` - A slice of paths to the dependency directories.
///
/// # Panics
///
/// * If path canonicalization fails for the catalog path or any dependency path.
/// * If [android_bp_file_from_file] panics (e.g., due to file read errors).
fn add_filegroups_from_parent_android_bp<F: FileProvider>(
    file_provider: &F,
    catalog: &mut Catalog,
    catalog_path: &Path,
    dependencies: &[&Path],
) {
    let mut existing_android_bp_files: HashSet<PathBuf> = catalog
        .android_bp_files
        .iter()
        .map(|a| a.file_path.canonicalize().unwrap().clone())
        .collect();

    for path in [&[catalog_path], dependencies].concat() {
        for path_android_bp in find_ancestor_android_bps(&path.canonicalize().unwrap()) {
            if existing_android_bp_files.contains(&path_android_bp)
                || existing_android_bp_files
                    .contains(&path_android_bp.canonicalize().unwrap_or(path_android_bp.clone()))
            {
                continue;
            }

            existing_android_bp_files.insert(path_android_bp.clone());
            catalog.android_bp_files.push(android_bp_file_from_file(
                file_provider,
                &path_android_bp,
                /* extract_protobuf_targets */ false,
            ));
        }
    }
}

/// Reads all VSIDL, Protobuf, and Android.bp files from a catalog directory and its dependencies.
///
/// This is the main entry point for parsing a VSIDL project structure from the filesystem.
/// It orchestrates the reading and parsing of different file types and populates a [Catalog] struct.
/// Handles both single `rust_protobuf` target mode and MPL (Multiple Protobuf Libraries) mode.
///
/// # Parameters
///
/// * `path` - The path to the root directory of the main VSIDL catalog.
/// * `dependencies` - A slice of paths to directories containing dependency VSIDL/proto files.
/// * `vsidl_syntax_path` - The path to the directory containing VSIDL syntax definition protos.
/// * `mpl` - If true, enables MPL mode, allowing multiple `rust_protobuf` targets across
///   the catalog and dependencies, and searches for ancestor `Android.bp` files.
///   If false, expects a single `rust_protobuf` target in the main catalog's `Android.bp`.
///
/// # Returns
///
/// A `Result` containing the populated [Catalog] struct on success.
///
/// # Errors
///
/// * If `path` is not a directory.
/// * If any file reading or parsing operation fails (e.g., [read_protobuf_files], [read_vsidl_files]).
/// * If MPL mode is false (`mpl = false`) and the catalog uses proto files or unit types, but no `Android.bp`
///   with a valid `rust_protobuf` target is found in the root of the `path` directory.
/// * If MPL mode is false (`mpl = false`) and [find_and_extract_proto_build_target_metadata] fails.
/// * If MPL mode is true (`mpl = true`) and path canonicalization fails during ancestor `Android.bp` search.
pub fn read_catalog(
    path: &Path,
    dependencies: &[&Path],
    vsidl_syntax_path: &Path,
) -> anyhow::Result<Catalog> {
    Ok(read_catalog_with_warnings(path, dependencies, vsidl_syntax_path)?.0)
}

pub fn read_catalog_with_warnings(
    path: &Path,
    dependencies: &[&Path],
    vsidl_syntax_path: &Path,
) -> anyhow::Result<(Catalog, Vec<DetailedError>)> {
    read_catalog_internal_with_warnings(
        &crate::file_provider::DiskFileProvider,
        path,
        dependencies,
        vsidl_syntax_path,
        false,
    )
}

pub fn read_catalog_using_pest(
    path: &Path,
    dependencies: &[&Path],
    vsidl_syntax_path: &Path,
) -> anyhow::Result<Catalog> {
    Ok(read_catalog_using_pest_with_warnings(path, dependencies, vsidl_syntax_path)?.0)
}

pub fn read_catalog_using_pest_with_warnings(
    path: &Path,
    dependencies: &[&Path],
    vsidl_syntax_path: &Path,
) -> anyhow::Result<(Catalog, Vec<DetailedError>)> {
    read_catalog_internal_with_warnings(
        &crate::file_provider::DiskFileProvider,
        path,
        dependencies,
        vsidl_syntax_path,
        true,
    )
}

/// Reads the CATALOG_UPDATE file in the given path and returns the list of dependency paths.
fn get_dependencies_from_catalog_update<F: FileProvider>(
    file_provider: &F,
    path: &Path,
) -> anyhow::Result<Vec<PathBuf>> {
    let mut dependencies = Vec::new();
    let catalog_update_path = path.join("CATALOG_UPDATE");
    if file_provider.exists(&catalog_update_path) {
        let content = file_provider.read_to_string(&catalog_update_path)?;
        let catalog_update =
            text_format::parse_from_str::<CatalogUpdate>(&content).map_err(|e| {
                anyhow!("Failed to parse CATALOG_UPDATE at {catalog_update_path:?}: {e}")
            })?;
        for dep_path_str in catalog_update.dependency_catalog_paths {
            let dep_path = path.join(dep_path_str);
            if file_provider.exists(&dep_path) {
                dependencies.push(dep_path);
            } else {
                eprintln!(
                    "Warning: Dependency path {dep_path:?} listed in {catalog_update_path:?} does not exist. Skipping."
                );
            }
        }
    }
    Ok(dependencies)
}

/// Recursively finds all transitive dependencies by reading CATALOG_UPDATE files.
pub(crate) fn resolve_transitive_dependencies<F: FileProvider>(
    file_provider: &F,
    path: &Path,
    initial_dependencies: &[&Path],
) -> anyhow::Result<Vec<PathBuf>> {
    let mut all_deps = Vec::new();
    let mut worklist: Vec<PathBuf> = initial_dependencies.iter().map(|p| p.to_path_buf()).collect();
    let mut visited = HashSet::new();

    if let Ok(canonical_path) = file_provider.canonicalize(path) {
        visited.insert(canonical_path);
    }

    // Pick up dependencies from the main catalog if it contains a CATALOG_UPDATE file
    worklist.extend(get_dependencies_from_catalog_update(file_provider, path)?);

    while let Some(dir) = worklist.pop() {
        let canonical_dir = if file_provider.exists(&dir) {
            file_provider
                .canonicalize(&dir)
                .map_err(|e| anyhow!("Failed to canonicalize dependency path {dir:?}: {e}"))?
        } else {
            dir.clone()
        };
        if visited.contains(&canonical_dir) {
            continue;
        }
        visited.insert(canonical_dir);
        all_deps.push(dir.clone());

        worklist.extend(get_dependencies_from_catalog_update(file_provider, &dir)?);
    }
    // Reverse to maintain some level of original order (optional, but worklist.pop() reverses it)
    all_deps.reverse();
    Ok(all_deps)
}

pub fn read_catalog_internal<F: FileProvider>(
    file_provider: &F,
    path: &Path,
    dependencies: &[&Path],
    vsidl_syntax_path: &Path,
    use_pest_parser: bool,
) -> anyhow::Result<Catalog> {
    Ok(read_catalog_internal_with_warnings(
        file_provider,
        path,
        dependencies,
        vsidl_syntax_path,
        use_pest_parser,
    )?
    .0)
}

/// Returns a catalog and parser warnings (if any)
pub fn read_catalog_internal_with_warnings<F: FileProvider>(
    file_provider: &F,
    path: &Path,
    dependencies: &[&Path],
    vsidl_syntax_path: &Path,
    use_pest_parser: bool,
) -> anyhow::Result<(Catalog, Vec<DetailedError>)> {
    if !file_provider.is_dir(path) {
        bail!("`{path:?}` is not a folder.");
    }
    let resolved_dependencies = resolve_transitive_dependencies(file_provider, path, dependencies)?;
    let resolved_dependencies_refs: Vec<&Path> =
        resolved_dependencies.iter().map(|p| p.as_path()).collect();

    let mut read_catalogs = std::collections::HashSet::new();
    let mut catalog = Catalog::new();
    let mut all_warnings = Vec::new();
    catalog.catalog_path = file_provider.canonicalize(path).ok();

    let mut visited_files = HashSet::new();
    let mut all_vsidl_files = Vec::new();

    // Parse .proto files
    catalog.proto_descriptors.extend(read_protobuf_files(
        file_provider,
        path,
        &resolved_dependencies_refs,
        vsidl_syntax_path,
        &mut visited_files,
    )?);

    // Gather Android.bp files from catalog
    catalog.android_bp_files.extend(get_android_bp_files(file_provider, path, &mut visited_files));

    if let Ok(canonical_path) = file_provider.canonicalize(path) {
        read_catalogs.insert(canonical_path);
    } else {
        read_catalogs.insert(path.to_path_buf());
    }

    // Parse .proto and .vsidl dependencies
    for dir in &resolved_dependencies {
        let canonical_dir = file_provider.canonicalize(dir).unwrap_or(dir.clone());
        if read_catalogs.contains(&canonical_dir) {
            continue;
        }
        read_catalogs.insert(canonical_dir);
        catalog.dependencies_path.push(dir.to_path_buf());
        catalog.proto_descriptors.extend(read_protobuf_files(
            file_provider,
            dir,
            &resolved_dependencies_refs,
            vsidl_syntax_path,
            &mut visited_files,
        )?);

        // Gather Android.bp files from dependencies
        catalog.android_bp_files.extend(get_android_bp_files(
            file_provider,
            dir,
            &mut visited_files,
        ));

        if use_pest_parser {
            let (entries, mut warnings) =
                read_vsidl_files_using_pest(file_provider, dir, &mut visited_files)?;
            all_warnings.append(&mut warnings);
            all_vsidl_files.extend(entries);
        } else {
            all_vsidl_files.extend(read_vsidl_files(file_provider, dir, &mut visited_files)?);
        }
    }

    add_filegroups_from_parent_android_bp(
        file_provider,
        &mut catalog,
        path,
        &resolved_dependencies_refs,
    );

    // update proto descriptor metadata
    find_and_extract_proto_build_target_metadata_mpl(&mut catalog);

    // Parse .vsidl files
    if use_pest_parser {
        let (entries, mut warnings) =
            read_vsidl_files_using_pest(file_provider, path, &mut visited_files)?;
        all_warnings.append(&mut warnings);
        all_vsidl_files.extend(entries);
    } else {
        all_vsidl_files.extend(read_vsidl_files(file_provider, path, &mut visited_files)?);
    }
    if let Some(canonical_catalog_path) = &catalog.catalog_path {
        for (canonical_file_path, entry) in all_vsidl_files {
            if canonical_file_path.starts_with(canonical_catalog_path) {
                let rel_path = canonical_file_path
                    .strip_prefix(canonical_catalog_path)
                    .unwrap_or(&canonical_file_path)
                    .to_path_buf();
                catalog.catalog_vsidl_files.push((rel_path, entry));
            } else {
                catalog.dependencies_vsidl_files.push(entry);
            }
        }
    } else {
        for (_, entry) in all_vsidl_files {
            catalog.dependencies_vsidl_files.push(entry);
        }
    }

    Ok((catalog, all_warnings))
}

/// Finds a file named "Android.bp" directly within the specified directory (non-recursive).
///
/// # Parameters
///
/// * `directory` - The path to the directory to search in.
///
/// # Returns
///
/// An `Option<PathBuf>` containing the path to the "Android.bp" file if found,
/// otherwise `None`. Returns `None` if `directory` is not a valid directory.
fn find_android_bp(directory: &Path) -> Option<PathBuf> {
    if !directory.is_dir() {
        return None;
    }
    for entry in WalkDir::new(directory).max_depth(1).into_iter().filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.file_name() == Some(std::ffi::OsStr::new("Android.bp")) {
            return Some(path.to_owned());
        }
    }
    None
}

/// Updates the [ProtoBuildTargetMetadata] for each proto descriptor in the catalog using MPL mode logic.
///
/// In MPL mode, proto descriptors might initially have generic metadata. This function
/// iterates through all collected `Android.bp` files, builds a map from absolute proto file paths
/// to their specific build target metadata, and then updates the metadata for each
/// descriptor in the `catalog.proto_descriptors` list based on this map.
///
/// # Parameters
///
/// * `catalog` - A mutable reference to the [Catalog] being processed.
///
/// # Note
///
/// Errors related to missing metadata for a proto file (i.e., a proto file isn't covered by any
/// `rust_protobuf` target in the collected `Android.bp` files) are not handled here but are expected
/// to be caught by later processing stages, such as context condition checks ([ProtoMetadata CoCo]).
fn find_and_extract_proto_build_target_metadata_mpl(catalog: &mut Catalog) {
    let proto_to_metadata = proto_file_to_metadata(&catalog.android_bp_files);

    for proto_descriptor in &mut catalog.proto_descriptors {
        let absolute_file_name =
            proto_descriptor.0.folder.clone().join(proto_descriptor.1.name.clone().unwrap());

        // Canonicalize the path to resolve any symlinks (like those in Shadow Workspace)
        // so it matches the keys in proto_to_metadata.
        let lookup_key = absolute_file_name.canonicalize().unwrap_or(absolute_file_name);

        if let Some(metadata) = proto_to_metadata.get(&lookup_key) {
            proto_descriptor.0.target_name = metadata.target_name.clone();
            proto_descriptor.0.crate_name = metadata.crate_name.clone();
        }

        // Error for this scenario are handled by ProtoMetadata CoCo.
    }
}

#[cfg(test)]
mod test {
    use super::resolve_transitive_dependencies;
    use crate::catalog::find_android_bp;
    use crate::catalog::list_files_with_extension;
    use crate::catalog::read_catalog;
    use crate::catalog::read_vsidl_files;
    use crate::file_provider::DiskFileProvider;
    use crate::get_vsidl_syntax_default_path;
    use googletest::assert_that;
    use googletest::matchers::unordered_elements_are;
    use googletest::prelude::eq;
    use std::env;
    use std::fs::File;
    use std::path::Path;
    use std::path::PathBuf;
    use tempfile::tempdir;

    #[test]
    fn test_read_valid_catalog_succeeds() {
        let catalog = read_catalog(Path::new("tests_vsidl_v1/full_catalog/"), &[], Path::new("./"));
        assert!(catalog.is_ok());
        let catalog = catalog.unwrap();
        let expected_proto_files = ["proto/messages.proto", "proto/rpc.proto"];
        assert!(expected_proto_files.iter().all(|f| {
            catalog.proto_descriptors.iter().any(|(_, fd)| fd.name.as_ref().unwrap() == f)
        }));
        assert_that!(
            catalog
                .catalog_vsidl_files
                .iter()
                .map(|item| item.0.display().to_string())
                .collect::<Vec<_>>(),
            unordered_elements_are![
                eq("vsidl/test_service.vsidl"),
                eq("vsidl/test_someip_mapping.vsidl")
            ]
        );
        assert!(catalog.dependencies_vsidl_files.is_empty());
    }

    #[test]
    fn test_read_valid_catalog_with_dependency_succeeds() {
        let catalog = read_catalog(
            Path::new("tests_vsidl_v1/full_catalog/"),
            &[Path::new("tests_vsidl_v1/dependent_catalog/")],
            Path::new("./"),
        );
        assert!(catalog.is_ok());
        let catalog = catalog.unwrap();
        let expected_proto_files = ["dep.proto"];
        assert!(expected_proto_files.iter().all(|f| {
            catalog.proto_descriptors.iter().any(|(_, fd)| fd.name.as_ref().unwrap() == f)
        }));
        assert!(catalog.dependencies_vsidl_files.len() == 2);
    }

    #[test]
    fn test_read_valid_catalog_with_dependency_duplicated_succeeds() {
        let catalog = read_catalog(
            Path::new("tests_vsidl_v1/full_catalog/"),
            &[
                Path::new("tests_vsidl_v1/dependent_catalog/"),
                Path::new("tests_vsidl_v1/dependent_catalog/"),
            ],
            Path::new("./"),
        );
        assert!(catalog.is_ok());
        let catalog = catalog.unwrap();
        assert!(catalog.dependencies_vsidl_files.len() == 2);
    }

    #[test]
    fn test_parse_catalog_without_android_bp_succeeds() {
        // Given
        let catalog_path = Path::new("tests_vsidl_v1/no_android_bp/");
        let vsidl_syntax_path = Path::new("./");

        // When (read in files == syntax is correct)
        let res = read_catalog(
            catalog_path,
            &[], // dependencies
            vsidl_syntax_path,
        );

        // Then
        assert!(res.is_ok());
    }

    #[test]
    fn test_parse_catalog_only_using_types_from_dependencies_succeeds() {
        // Given
        let catalog_path = Path::new("tests_vsidl_v1/type_usage_from_dependency/");
        let vsidl_syntax_path = Path::new("./");

        // When
        let res = read_catalog(
            catalog_path,
            &[Path::new("tests_vsidl_v1/dependent_catalog/")], // dependencies
            vsidl_syntax_path,
        );

        // Then
        assert!(res.is_ok());
    }

    #[test]
    fn test_parse_catalog_with_mpl_add_parent_android_bp() {
        // Given
        let catalog_path = Path::new("tests_vsidl_v1/no_android_bp/");
        let vsidl_syntax_path = Path::new("./");

        // When
        let res = read_catalog(
            catalog_path,
            &[], // dependencies
            vsidl_syntax_path,
        );

        // Then
        assert!(res.is_ok());
        assert!(!res.unwrap().android_bp_files.is_empty());
    }

    #[test]
    fn test_list_files_with_extension_empty_extension() {
        let temp_dir = tempdir().unwrap();
        let file_provider = DiskFileProvider {};
        let result = list_files_with_extension(&file_provider, temp_dir.path(), "");
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().to_string(), "Extension must not be empty");
    }

    #[test]
    fn test_list_files_with_extension_success() {
        let temp_dir = tempdir().unwrap();
        let file_path = temp_dir.path().join("test.txt");
        File::create(&file_path).unwrap();
        let file_path = temp_dir.path().join("test_without_extension");
        File::create(&file_path).unwrap();
        let file_provider = DiskFileProvider {};
        let result = list_files_with_extension(&file_provider, temp_dir.path(), "txt");
        assert!(result.is_ok());
        assert_eq!(result.unwrap().len(), 1);
    }

    #[test]
    fn test_read_vsidl_files_parse_error() {
        let temp_dir = tempdir().unwrap();
        let malformed_vsidl_path = temp_dir.path().join("malformed.vsidl");
        std::fs::write(&malformed_vsidl_path, "this is not valid vsidl textproto").unwrap();

        let file_provider = DiskFileProvider {};
        let mut visited_files = std::collections::HashSet::new();
        let result = read_vsidl_files(&file_provider, temp_dir.path(), &mut visited_files);
        assert!(result.is_err());
        let error_message = result.unwrap_err().to_string();
        assert!(error_message.contains(malformed_vsidl_path.to_str().unwrap()));
    }

    #[test]
    fn test_get_vsidl_syntax_default_path() {
        // GIVEN the ANDROID_BUILD_TOP environment variable is set
        let temp_dir = tempdir().unwrap();
        // SAFETY: Test code
        // Note: set_var and remove_var have always been unsound when called in
        // a multi-threaded context. They are marked unsafe in edition 2024.
        // See https://doc.rust-lang.org/edition-guide/rust-2024/newly-unsafe-functions.html#stdenvset_var-remove_var
        unsafe { env::set_var("ANDROID_BUILD_TOP", temp_dir.path().to_str().unwrap()) };

        // WHEN getting the VSIDL syntax default path
        let result = get_vsidl_syntax_default_path();

        // THEN the result should be the expected path based on ANDROID_BUILD_TOP
        assert!(result.is_ok());
        assert_eq!(
            result.unwrap(),
            temp_dir.path().join("system/software_defined_vehicle/vsidl/language/src/protos/")
        );

        // GIVEN the ANDROID_BUILD_TOP environment variable is unset
        // SAFETY: Test code
        // Note: set_var and remove_var have always been unsound when called in
        // a multi-threaded context. They are marked unsafe in edition 2024.
        // See https://doc.rust-lang.org/edition-guide/rust-2024/newly-unsafe-functions.html#stdenvset_var-remove_var
        unsafe { env::remove_var("ANDROID_BUILD_TOP") };

        // WHEN getting the VSIDL syntax default path again
        let result = get_vsidl_syntax_default_path();

        // THEN the result should be the fallback path "."
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), PathBuf::from("."));
    }

    #[test]
    fn test_read_catalog_path_is_not_dir() {
        let temp_file = tempfile::NamedTempFile::new().unwrap();
        let result = read_catalog(temp_file.path(), &[], Path::new("./"));
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("is not a folder"));
    }

    #[test]
    fn test_read_catalog_with_transitive_dependency_succeeds() {
        let catalog = read_catalog(
            Path::new("tests_vsidl_v1/transitive_dependency/catalog_a/"),
            &[Path::new("tests_vsidl_v1/transitive_dependency/catalog_b/")],
            Path::new("./"),
        );
        assert!(catalog.is_ok());
        let catalog = catalog.unwrap();
        // Now it should find c.proto because it looks at CATALOG_UPDATE
        let found_c_proto =
            catalog.proto_descriptors.iter().any(|(_, fd)| fd.name.as_ref().unwrap() == "c.proto");
        assert!(found_c_proto);
    }

    #[test]
    fn test_read_catalog_with_circular_dependency_succeeds() {
        // Create a circular dependency: a -> b -> c -> b
        let temp_dir = tempfile::tempdir().unwrap();
        let a_dir = temp_dir.path().join("catalog_a");
        let b_dir = temp_dir.path().join("catalog_b");
        let c_dir = temp_dir.path().join("catalog_c");
        std::fs::create_dir(&a_dir).unwrap();
        std::fs::create_dir(&b_dir).unwrap();
        std::fs::create_dir(&c_dir).unwrap();

        std::fs::write(a_dir.join("CATALOG_UPDATE"), "dependency_catalog_paths: \"../catalog_b\"")
            .unwrap();
        std::fs::write(b_dir.join("CATALOG_UPDATE"), "dependency_catalog_paths: \"../catalog_c\"")
            .unwrap();
        std::fs::write(c_dir.join("CATALOG_UPDATE"), "dependency_catalog_paths: \"../catalog_b\"")
            .unwrap();

        let file_provider = DiskFileProvider {};
        let result = resolve_transitive_dependencies(&file_provider, &a_dir, &[]);

        assert!(result.is_ok());
        let deps = result.unwrap();
        assert_eq!(deps.len(), 2);
    }

    #[test]
    fn test_read_catalog_with_dependencies_from_main_catalog_succeeds() {
        let catalog = read_catalog(
            Path::new("tests_vsidl_v1/transitive_dependency/catalog_a/"),
            &[], // No explicit dependencies
            Path::new("./"),
        );
        assert!(catalog.is_ok());
        let catalog = catalog.unwrap();
        // It should find c.proto because catalog_a -> catalog_b -> catalog_c
        let found_c_proto =
            catalog.proto_descriptors.iter().any(|(_, fd)| fd.name.as_ref().unwrap() == "c.proto");
        assert!(found_c_proto);
    }

    #[test]
    fn test_find_android_bp_path_is_not_dir() {
        let temp_file = tempfile::NamedTempFile::new().unwrap();
        assert!(find_android_bp(temp_file.path()).is_none());
    }

    #[test]
    fn test_read_catalog_with_overlapping_dependency_paths_succeeds() {
        let temp_dir = tempfile::tempdir().unwrap();
        let main_dir = temp_dir.path().join("catalog_main");
        let dep_dir = temp_dir.path().join("catalog_dep");
        std::fs::create_dir(&main_dir).unwrap();
        std::fs::create_dir(&dep_dir).unwrap();

        // 1. Create CATALOG_UPDATE in main pointing to dep
        std::fs::write(
            main_dir.join("CATALOG_UPDATE"),
            "dependency_catalog_paths: \"../catalog_dep\"",
        )
        .unwrap();

        // 2. Create CATALOG_UPDATE in dep
        std::fs::write(dep_dir.join("CATALOG_UPDATE"), "output_path: \"..\"").unwrap();

        // 3. Create Android.bp in dep
        std::fs::write(
            dep_dir.join("Android.bp"),
            r#"
            rust_protobuf {
                name: "libdep_proto",
                crate_name: "dep_proto",
                protos: ["dep.proto"],
            }
            filegroup {
                name: "dep_fg",
                srcs: ["dep.proto"],
            }
            "#,
        )
        .unwrap();

        // 4. Create a placeholder vsidl file in dep
        std::fs::write(
            dep_dir.join("dep.vsidl"),
            r#"
            # proto-file: //system/software_defined_vehicle/vsidl/language/src/protos/sdv/vsidl/v1/syntax.proto
            # proto-message: VsidlEntry
            package: "com.example.dep"
            "#,
        )
        .unwrap();

        // 5. Create a placeholder vsidl file in main
        std::fs::write(
            main_dir.join("main.vsidl"),
            r#"
            # proto-file: //system/software_defined_vehicle/vsidl/language/src/protos/sdv/vsidl/v1/syntax.proto
            # proto-message: VsidlEntry
            package: "com.example.main"
            "#,
        )
        .unwrap();

        // We pass the parent temp_dir of dep_dir as initial dependency to simulate walking the parent,
        // while CATALOG_UPDATE points directly to dep_dir.
        let result = read_catalog(
            &main_dir,
            &[temp_dir.path()], // Pass the parent directory as dependency
            Path::new("./"),
        );

        assert!(result.is_ok());
        let catalog = result.unwrap();

        // Verify that Android.bp in dep was collected exactly once
        let bp_count = catalog
            .android_bp_files
            .iter()
            .filter(|bp| bp.file_path.file_name().unwrap() == "Android.bp")
            .count();
        assert_eq!(bp_count, 1);

        // Verify that dep.vsidl was parsed exactly once as a dependency vsidl
        assert_eq!(catalog.dependencies_vsidl_files.len(), 1);
        assert_eq!(catalog.dependencies_vsidl_files[0].package, "com.example.dep");

        // Verify that main.vsidl was parsed exactly once as a catalog vsidl
        assert_eq!(catalog.catalog_vsidl_files.len(), 1);
        assert_eq!(catalog.catalog_vsidl_files[0].1.package, "com.example.main");
    }
}
