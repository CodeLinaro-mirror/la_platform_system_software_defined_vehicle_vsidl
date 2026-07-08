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

use crate::{FindingCollector, FindingId, impl_context_condition_symtab};
use vsidl_v1_common::visitors::visitor::VsidlVisitor;
use vsidl_v1_symbols::specific_symbols::service_bundle_instance_symbol::ServiceBundleInstanceSymbol;
use vsidl_v1_symbols::symbol_table::SymbolTable;
use vsidl_v1_symbols::symbol_table_checker::SymbolTableChecker;

#[derive(Debug, Default)]
pub struct MonitoredBundleHealthPublisherExists {
    finding_collector: FindingCollector,
}

impl_context_condition_symtab!(MonitoredBundleHealthPublisherExists);
impl VsidlVisitor for MonitoredBundleHealthPublisherExists {}

const HEARTBEAT_MESSAGE_FQN: &str = "com.android.sdv.health.ServiceHeartbeat";

impl SymbolTableChecker for MonitoredBundleHealthPublisherExists {
    fn check_service_bundle_instance(
        &mut self,
        symbol_table: &SymbolTable,
        instance: &ServiceBundleInstanceSymbol,
    ) {
        if instance.ast_node.health.is_none() {
            return;
        }

        let bundle = match instance.service_bundle(symbol_table) {
            Some(b) => b,
            None => return,
        };

        let has_heartbeat_publisher = bundle
            .publishers(symbol_table)
            .iter()
            .any(|p| p.message(symbol_table).full_name(symbol_table) == HEARTBEAT_MESSAGE_FQN);

        if !has_heartbeat_publisher {
            self.finding_collector.error(
                FindingId::HealthPublisherMissing,
                format!(
                    "Service bundle instance '{}' specifies health monitoring, but the service bundle '{}' does not have a publisher for '{}'.",
                    instance.name(),
                    bundle.full_name(symbol_table),
                    HEARTBEAT_MESSAGE_FQN
                ),
                Some(format!("Publisher for '{}' is missing in service bundle", HEARTBEAT_MESSAGE_FQN)),
                vec![instance.ast_node.health.as_ref().and_then(|h| h.span.clone().into_option())],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FindingSeverity;
    use crate::context_condition::ContextCondition;
    use std::path::PathBuf;
    use vsidl_v1::syntax::host::Vm;
    use vsidl_v1::syntax::host::vm::ServiceBundleInstance;
    use vsidl_v1::syntax::host::vm::service_bundle_instance::Health;
    use vsidl_v1::syntax::service_bundle::Publisher;
    use vsidl_v1::syntax::{Host, ServiceBundle, VsidlEntry};
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;
    use vsidl_v1_symbols::symbol_table_linker::SymbolTableLinker;

    fn create_catalog(with_heartbeat: bool) -> Catalog {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        if with_heartbeat {
            let mut publ = Publisher::new();
            publ.message = "com.android.sdv.health.ServiceHeartbeat".to_string();
            publ.topic.push("heartbeat".to_string());
            publ.capacity = 8;
            bundle.publisher.push(publ);
        }
        vsidl_entry.service_bundle.push(bundle);

        let mut apex = vsidl_v1::syntax::Apex::new();
        apex.name = "my_apex".to_string();
        let mut manifest = vsidl_v1::syntax::apex::ServiceBundleManifest::new();
        manifest.name = "MyService".to_string();
        manifest.service_bundle = ".sdv.test.MyService".to_string();
        apex.service_bundle_manifest.push(manifest);
        vsidl_entry.apex.push(apex);

        let mut host = Host::new();
        host.name = "host1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm1".to_string();
        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());
        inst.service_bundle_manifest = ".sdv.test.my_apex.MyService".to_string();

        let mut health = Health::new();
        health.period_ms = 1000;
        health.num_periods = 3;
        inst.health = protobuf::MessageField::some(health);

        vm.service_bundle_instance.push(inst);
        host.vm.push(vm);
        vsidl_entry.host.push(host);

        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        catalog
    }

    #[test]
    fn test_health_publisher_missing_error() {
        let catalog = create_catalog(false);
        let mut creator = SymbolTableCreator::new();
        creator.set_target_api(vsidl_v1_symbols::TargetApi::Latest);
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut check = MonitoredBundleHealthPublisherExists::default();
        check.check_linked_symbol_table(linker.symbol_table());

        assert!(check.any_finding_contains(
            FindingSeverity::Error,
            "does not have a publisher for 'com.android.sdv.health.ServiceHeartbeat'"
        ));
        assert!(check.is_err());
    }

    #[test]
    fn test_health_publisher_exists_ok() {
        let mut catalog = create_catalog(true);

        // Add heartbeat message descriptor
        let mut descriptor = protobuf::descriptor::FileDescriptorProto::new();
        descriptor.name = Some("heartbeat.proto".to_string());
        descriptor.package = Some("com.android.sdv.health".to_string());
        let mut msg = protobuf::descriptor::DescriptorProto::new();
        msg.name = Some("ServiceHeartbeat".to_string());
        descriptor.message_type.push(msg);
        let metadata = vsidl_v1_common::catalog::ProtoBuildTargetMetadata {
            folder: PathBuf::new(),
            target_name: Some("test_target".to_string()),
            crate_name: Some("test_crate".to_string()),
        };
        catalog.proto_descriptors.push((metadata, descriptor));

        let mut creator = SymbolTableCreator::new();
        creator.set_target_api(vsidl_v1_symbols::TargetApi::Latest);
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut check = MonitoredBundleHealthPublisherExists::default();
        check.check_linked_symbol_table(linker.symbol_table());

        assert!(check.is_ok());
    }
}
