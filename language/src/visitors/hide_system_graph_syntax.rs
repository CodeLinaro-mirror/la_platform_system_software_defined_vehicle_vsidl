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
//! Removes system graph from the AST

use crate::impl_traverse_catalog_mut;
use crate::visitor_mut::{AstNodeMut, VsidlVisitorMut};
use vsidl_v1::syntax::VsidlEntry;

#[derive(Default)]
pub struct HideSystemGraphSyntax {}
impl_traverse_catalog_mut!(HideSystemGraphSyntax);

impl VsidlVisitorMut for HideSystemGraphSyntax {
    fn start_visit_vsidl_entry(&mut self, node: &mut VsidlEntry) {
        node.apex.clear();
        node.host.clear();
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use vsidl_v1::syntax::Apex;
    use vsidl_v1::syntax::Host;
    use vsidl_v1_types::Catalog;

    #[test]
    fn test_should_hide_system_graph_syntax() {
        // GIVEN A catalog with system graph syntax blocks
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.apex.push(Apex::new());
        vsidl_entry.host.push(Host::new());
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        // WHEN executing the visitor (flag is default disabled in tests)
        HideSystemGraphSyntax::traverse(&mut catalog);

        // THEN system graph syntax blocks are cleared out
        let entry = &catalog.catalog_vsidl_files[0].1;
        assert!(entry.apex.is_empty());
        assert!(entry.host.is_empty());
    }
}
