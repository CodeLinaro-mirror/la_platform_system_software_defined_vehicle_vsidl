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

//! Sets an implicit name for the service bundle manifest based on the service bundle.
//! This removes the forced copy paste of the string.
//!
//! Instead of
//! ```vsidlc
//! apex {
//!   service_bundle_manifest {
//!    name: "Manager"
//!    service_bundle: "Manager"
//!  }
//! ```
//!
//! Developers can just write
//! ```vsidlc
//! apex {
//!   service_bundle_manifest {
//!    service_bundle: "Manager"
//!  }
//! ```

use crate::impl_traverse_catalog_mut;
use crate::visitor_mut::{AstNodeMut, VsidlVisitorMut};
use vsidl_v1::syntax::apex::ServiceBundleManifest;

#[derive(Default)]
pub struct ImplicitServiceBundleManifestName {}
impl_traverse_catalog_mut!(ImplicitServiceBundleManifestName);

impl VsidlVisitorMut for ImplicitServiceBundleManifestName {
    fn start_visit_service_bundle_manifest(&mut self, node: &mut ServiceBundleManifest) {
        if node.name.is_empty() && !node.service_bundle.is_empty() {
            let unqualified_bundle_name = node
                .service_bundle
                .split('.')
                .next_back()
                .unwrap_or("") // next_back on a String can never return None
                .to_string();

            if unqualified_bundle_name.is_empty() {
                return;
            }

            node.name = unqualified_bundle_name;

            // Assign error messages to the source of the implicit name, i.e., the
            // manifest's service_bundle field
            node.name_span = node.service_bundle_span.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vsidl_v1::syntax::apex::ServiceBundleManifest;

    #[test]
    fn test_implicit_name_from_unqualified_service_bundle() {
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "".to_string();
        manifest.service_bundle = "com.example.Manager".to_string();

        let mut visitor = ImplicitServiceBundleManifestName::default();
        visitor.start_visit_service_bundle_manifest(&mut manifest);

        assert_eq!(manifest.name, "Manager");
        assert_eq!(manifest.name_span, manifest.service_bundle_span);
    }

    #[test]
    fn test_implicit_name_no_dots() {
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "".to_string();
        manifest.service_bundle = "Manager".to_string();

        let mut visitor = ImplicitServiceBundleManifestName::default();
        visitor.start_visit_service_bundle_manifest(&mut manifest);

        assert_eq!(manifest.name, "Manager");
        assert_eq!(manifest.name_span, manifest.service_bundle_span);
    }

    #[test]
    fn test_explicit_name_kept() {
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "ExplicitName".to_string();
        manifest.service_bundle = "com.example.Manager".to_string();
        // Set name_span to something to ensure it isn't overwritten.
        // For simplicity, we just check that the name wasn't changed.

        let mut visitor = ImplicitServiceBundleManifestName::default();
        visitor.start_visit_service_bundle_manifest(&mut manifest);

        assert_eq!(manifest.name, "ExplicitName");
        assert!(manifest.name_span.into_option().is_none());
    }

    #[test]
    fn test_empty_service_bundle() {
        let mut manifest = ServiceBundleManifest::new();
        manifest.name = "".to_string();
        manifest.service_bundle = "".to_string();

        let mut visitor = ImplicitServiceBundleManifestName::default();
        visitor.start_visit_service_bundle_manifest(&mut manifest);

        assert_eq!(manifest.name, "");
    }
}
