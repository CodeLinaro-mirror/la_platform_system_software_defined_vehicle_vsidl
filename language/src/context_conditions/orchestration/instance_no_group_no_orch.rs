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
pub struct OrchestrationInstanceNoGroupNoOrch {
    finding_collector: FindingCollector,
}

impl_context_condition_symtab!(OrchestrationInstanceNoGroupNoOrch);
impl VsidlVisitor for OrchestrationInstanceNoGroupNoOrch {}

impl SymbolTableChecker for OrchestrationInstanceNoGroupNoOrch {
    fn check_service_bundle_instance(
        &mut self,
        _symbol_table: &SymbolTable,
        instance: &ServiceBundleInstanceSymbol,
    ) {
        if instance.ast_node.group.is_empty() && instance.ast_node.orchestration.is_none() {
            let names = instance.ast_node.name.join(", ");
            self.finding_collector.warn(
                FindingId::OrchestrationInstanceNoGroupNoOrch,
                format!(
                    "Service Bundle instance '{}' will not be started. It is in no group and has no explicit orchestration configuration.",
                    names
                ),
                Some("Instance will not be started. No group and no orchestration configuration specified.".to_string()),
                vec![instance.ast_node.span.clone().into_option()],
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
    use vsidl_v1::syntax::host::vm::service_bundle_instance::InstanceOrchestration;
    use vsidl_v1::syntax::{Host, ServiceBundle, VsidlEntry};
    use vsidl_v1_common::AstNode;
    use vsidl_v1_common::Catalog;
    use vsidl_v1_symbols::symbol_table_creator::SymbolTableCreator;
    use vsidl_v1_symbols::symbol_table_linker::SymbolTableLinker;

    fn setup_catalog(instance: ServiceBundleInstance) -> Catalog {
        let mut catalog = Catalog::new();
        let mut vsidl_entry = VsidlEntry::new();
        vsidl_entry.package = "sdv.test".to_string();

        let mut bundle = ServiceBundle::new();
        bundle.name = "MyService".to_string();
        vsidl_entry.service_bundle.push(bundle);

        let mut host = Host::new();
        host.name = "host1".to_string();
        let mut vm = Vm::new();
        vm.name = "vm1".to_string();

        vm.service_bundle_instance.push(instance);
        host.vm.push(vm);
        vsidl_entry.host.push(host);
        catalog.catalog_vsidl_files.push((PathBuf::from("test.vsidl"), vsidl_entry));

        catalog
    }

    #[test]
    fn test_instance_no_group_no_orch_warning() {
        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());
        inst.service_bundle_manifest = "MyService".to_string();

        let catalog = setup_catalog(inst);
        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut check = OrchestrationInstanceNoGroupNoOrch::default();
        check.check_linked_symbol_table(linker.symbol_table());

        assert!(check.is_ok());
        assert!(check.any_finding_contains(
            FindingSeverity::Warn,
            "Service Bundle instance 'inst1' will not be started. It is in no group and has no explicit orchestration configuration."
        ));
    }

    #[test]
    fn test_instance_with_group_ok() {
        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());
        inst.service_bundle_manifest = "MyService".to_string();
        inst.group.push("my_group".to_string());

        let catalog = setup_catalog(inst);
        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut check = OrchestrationInstanceNoGroupNoOrch::default();
        check.check_linked_symbol_table(linker.symbol_table());

        assert!(check.is_ok());
        assert!(!check.has_findings());
    }

    #[test]
    fn test_instance_with_orch_ok() {
        let mut inst = ServiceBundleInstance::new();
        inst.name.push("inst1".to_string());
        inst.service_bundle_manifest = "MyService".to_string();

        let orch = InstanceOrchestration::new();
        inst.orchestration = protobuf::MessageField::some(orch);

        let catalog = setup_catalog(inst);
        let mut creator = SymbolTableCreator::new();
        catalog.accept(&mut creator);
        let mut linker = SymbolTableLinker::from(creator);
        linker.execute();

        let mut check = OrchestrationInstanceNoGroupNoOrch::default();
        check.check_linked_symbol_table(linker.symbol_table());

        assert!(check.is_ok());
        assert!(!check.has_findings());
    }
}
