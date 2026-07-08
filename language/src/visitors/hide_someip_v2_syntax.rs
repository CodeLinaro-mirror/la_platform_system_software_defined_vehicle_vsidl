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
//! Removes SOME/IP v2 syntax blocks from the AST when the feature flag is disabled

use crate::impl_traverse_catalog_mut;
use crate::visitor_mut::{AstNodeMut, VsidlVisitorMut};
use vsidl_v1::syntax::VsidlEntry;

#[derive(Default)]
pub struct HideSomeIpV2Syntax {}
impl_traverse_catalog_mut!(HideSomeIpV2Syntax);

impl VsidlVisitorMut for HideSomeIpV2Syntax {
    fn start_visit_vsidl_entry(&mut self, node: &mut VsidlEntry) {
        node.someip_to_sdv.clear();
        node.sdv_to_someip.clear();
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use vsidl_v1::id_mapping::SdvToSomeIp;
    use vsidl_v1::id_mapping::SomeIpToSdv;
    use vsidl_v1_types::Catalog;

    #[test]
    fn test_should_hide_someip_v2_syntax_when_flag_disabled() {
        // GIVEN A catalog with v2 SOME/IP syntax blocks
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.someip_to_sdv.push(SomeIpToSdv::new());
        vsidl_entry.sdv_to_someip.push(SdvToSomeIp::new());
        catalog.catalog_vsidl_files.push((std::path::PathBuf::from("test.vsidl"), vsidl_entry));

        // WHEN executing the visitor (flag is default disabled in tests)
        HideSomeIpV2Syntax::traverse(&mut catalog);

        // THEN v2 SOME/IP syntax blocks are cleared out
        let entry = &catalog.catalog_vsidl_files[0].1;
        assert!(entry.someip_to_sdv.is_empty());
        assert!(entry.sdv_to_someip.is_empty());
    }
}
