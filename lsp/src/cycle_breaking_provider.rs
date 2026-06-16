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

use crate::lsp_file_provider::LspFileProvider;
use std::path::{Path, PathBuf};

/// A lightweight wrapper to break dependency cycles by mapping the true source
/// root to the shadow workspace root during canonicalization.
pub(crate) struct CycleBreakingProvider<'a> {
    pub(crate) inner: &'a LspFileProvider,
    pub(crate) source_root: PathBuf,
    pub(crate) shadow_root: PathBuf,
}

impl<'a> vsidl_v1_parser::file_provider::FileProvider for CycleBreakingProvider<'a> {
    fn read_to_string(&self, path: &Path) -> anyhow::Result<String> {
        self.inner.read_to_string(path)
    }

    fn list_files_with_extension(
        &self,
        path: &Path,
        extension: &str,
    ) -> anyhow::Result<Vec<PathBuf>> {
        self.inner.list_files_with_extension(path, extension)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.inner.is_dir(path)
    }

    fn exists(&self, path: &Path) -> bool {
        self.inner.exists(path)
    }

    fn canonicalize(&self, path: &Path) -> anyhow::Result<PathBuf> {
        let canonical = self.inner.canonicalize(path)?;
        if let Ok(rel) = canonical.strip_prefix(&self.source_root) {
            Ok(self.shadow_root.join(rel))
        } else {
            Ok(canonical)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use tempfile::TempDir;
    use vsidl_v1_parser::file_provider::{DiskFileProvider, FileProvider};

    #[test]
    fn test_cycle_breaking_provider_single_file() -> anyhow::Result<()> {
        let temp_dir = TempDir::new()?;
        let source_file = temp_dir.path().join("source.vsidl");
        std::fs::write(&source_file, "")?;
        let shadow_file = temp_dir.path().join("shadow.vsidl");
        std::fs::write(&shadow_file, "")?;

        let provider = LspFileProvider {
            document_store: Arc::new(Mutex::new(HashMap::new())),
            file_hashes: Arc::new(Mutex::new(HashMap::new())),
            disk_fallback: DiskFileProvider,
        };

        // Canonicalize real paths
        let canonical_source = provider.canonicalize(&source_file)?;
        let canonical_shadow = provider.canonicalize(&shadow_file)?;

        let wrapper = CycleBreakingProvider {
            inner: &provider,
            source_root: canonical_source.clone(),
            shadow_root: canonical_shadow.clone(),
        };

        // Test that exact match is mapped to shadow_root
        let result = wrapper.canonicalize(&source_file)?;
        assert_eq!(result, canonical_shadow);

        Ok(())
    }

    #[test]
    fn test_cycle_breaking_provider_directory() -> anyhow::Result<()> {
        let temp_dir = TempDir::new()?;

        let source_root = temp_dir.path().join("source_dir");
        std::fs::create_dir(&source_root)?;
        let source_file = source_root.join("catalog.vsidl");
        std::fs::write(&source_file, "")?;

        let shadow_root = temp_dir.path().join("shadow_dir");
        std::fs::create_dir(&shadow_root)?;
        let shadow_file = shadow_root.join("catalog.vsidl");
        std::fs::write(&shadow_file, "")?;

        let other_file = temp_dir.path().join("other.vsidl");
        std::fs::write(&other_file, "")?;

        let provider = LspFileProvider {
            document_store: Arc::new(Mutex::new(HashMap::new())),
            file_hashes: Arc::new(Mutex::new(HashMap::new())),
            disk_fallback: DiskFileProvider,
        };

        let canonical_source_root = provider.canonicalize(&source_root)?;
        let canonical_shadow_root = provider.canonicalize(&shadow_root)?;
        let canonical_other_file = provider.canonicalize(&other_file)?;

        let wrapper = CycleBreakingProvider {
            inner: &provider,
            source_root: canonical_source_root.clone(),
            shadow_root: canonical_shadow_root.clone(),
        };

        // Test that a file within source_root is prefix-mapped to shadow_root
        let mapped_file = wrapper.canonicalize(&source_file)?;
        let expected_shadow_file = provider.canonicalize(&shadow_file)?;
        assert_eq!(mapped_file, expected_shadow_file);

        // Test that a file outside source_root remains unchanged
        let unmapped_file = wrapper.canonicalize(&other_file)?;
        assert_eq!(unmapped_file, canonical_other_file);

        Ok(())
    }
}
