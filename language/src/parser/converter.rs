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

// Enables consistent conversion code even for AST nodes with only one rule
#![allow(clippy::single_match)]

use crate::DetailedError;
use crate::parse_number::parse_string;
use crate::vsidl_parser::Rule;
use anyhow::{Result, anyhow};
use pest::iterators::Pair;
use protobuf::MessageField;
use protobuf::well_known_types::any::Any;
use std::path::PathBuf;
use vsidl_v1::span::Span;
use vsidl_v1::syntax::host::Vm;
use vsidl_v1::syntax::host::vm::orchestration::{OrchestrationGroup, OrchestrationState};
use vsidl_v1::syntax::host::vm::service_bundle_instance::QualityOfService;
use vsidl_v1::syntax::host::vm::service_bundle_instance::instance_orchestration::OrchestrationState as InstanceOrchestrationState;
use vsidl_v1::syntax::host::vm::service_bundle_instance::quality_of_service::QualityOfServiceConfig;
use vsidl_v1::syntax::host::vm::service_bundle_instance::{Health, InstanceOrchestration};
use vsidl_v1::syntax::host::vm::{
    GroupsStates, InstancesStates, Orchestration, ServiceBundleInstance,
};
use vsidl_v1::syntax::service_bundle::{Client, Publisher, Server, Subscriber};
use vsidl_v1::syntax::{
    Apex, BuildConfiguration, Host, Metadata, Resource, ServiceBundle, VsidlEntry,
};

use vsidl_v1::diagnostics_syntax::DiagnosticsDeclaration;
use vsidl_v1::diagnostics_syntax::diagnostics_declaration;
use vsidl_v1::diagnostics_syntax::diagnostics_declaration::routine::Method as DiagnosticsMethod;

use vsidl_v1::id_mapping;
use vsidl_v1::someip::some_ip_mapping::sdv_type_mapping::rpc_interface::Method;
use vsidl_v1::someip::some_ip_mapping::sdv_type_mapping::topic;
use vsidl_v1::someip::some_ip_mapping::some_ip_instance_implementation::rpc_interface;
use vsidl_v1::someip::{
    SomeIpMapping, some_ip_mapping,
    some_ip_mapping::{
        sdv_type_mapping,
        sdv_type_mapping::{
            PublicationMapping, RpcInterfaceMapping, ServiceOrientedMapping, publication_mapping,
            rpc_interface_mapping, service_oriented_mapping,
        },
        some_ip_instance_implementation,
        some_ip_instance_implementation::event,
        some_ip_instance_mapping, some_ip_service_mapping,
    },
};
use vsidl_v1::someip_type::some_ip_type;
use vsidl_v1::someip_type::{
    self,
    some_ip_type::{some_ip_array, some_ip_string, some_ip_struct},
};

use vsidl_v1::VehicleAreaConfig::VehicleAreaConfig;
use vsidl_v1::VehiclePropConfig::VehiclePropConfig;
use vsidl_v1::VehiclePropertyAccess::VehiclePropertyAccess;
use vsidl_v1::VehiclePropertyChangeMode::VehiclePropertyChangeMode;
use vsidl_v1::vhal_proxy::VhalMapping;
use vsidl_v1::vhal_proxy::vhal_mapping::{
    AreaMapping as VhalAreaMapping, DataSource as VhalDataSource, DefaultValue as VhalDefaultValue,
    PropertyArea as VhalPropertyArea, VehicleProperty as VhalVehicleProperty,
    data_source::SdvAction as VhalSdvAction,
};

fn unquote(s: &str) -> String {
    if s.len() >= 2 && (s.starts_with('"') && s.ends_with('"'))
        || (s.starts_with('\'') && s.ends_with('\''))
    {
        return s[1..s.len() - 1].to_string();
    }
    s.to_string()
}

fn get_inner_str<'a>(pair: &'a Pair<'a, Rule>) -> Result<&'a str> {
    let span = pair.as_span();

    Ok(pair
        .clone()
        .into_inner()
        .find(|p| p.as_rule() != Rule::COMMENT)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected inner pair for string".to_string(),
                file_path: None,
                span: Some((span.start(), span.end())),
            })
        })?
        .as_str()
        .trim())
}

fn get_inner_pair<'a>(pair: &'a Pair<'a, Rule>) -> Result<Pair<'a, Rule>> {
    let span = pair.as_span();
    pair.clone().into_inner().find(|p| p.as_rule() != Rule::COMMENT).ok_or_else(|| {
        anyhow!(DetailedError {
            message: "Expected inner pair".to_string(),
            file_path: None,
            span: Some((span.start(), span.end())),
        })
    })
}

fn with_span<T, E: std::fmt::Display>(
    res: std::result::Result<T, E>,
    pair: &Pair<Rule>,
) -> Result<T> {
    res.map_err(|e| {
        anyhow!(DetailedError {
            message: e.to_string(),
            file_path: None,
            span: Some((pair.as_span().start(), pair.as_span().end())),
        })
    })
}

fn proto_span(pair: Pair<Rule>, file_path: &str) -> MessageField<Span> {
    Some(Span {
        file_path: file_path.to_string(),
        start: pair.as_span().start() as u32,
        end: pair.as_span().end() as u32,
        ..Default::default()
    })
    .into()
}

pub fn convert_to_vsidl_entry(pair: Pair<Rule>, file_path: &str) -> Result<VsidlEntry> {
    if pair.as_rule() != Rule::vsidl_file {
        return Err(anyhow!(DetailedError {
            message: format!("Expected vsidl_file, got {:?}", pair.as_rule()),
            file_path: Some(PathBuf::from(file_path)),
            span: Some((pair.as_span().start(), pair.as_span().end())),
        }));
    }
    let mut vsidl_entry = VsidlEntry::new();
    vsidl_entry.span = proto_span(pair.clone(), file_path);

    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::package => {
                let value = get_inner_pair(&item)?;
                vsidl_entry.package = unquote(value.as_str());
                vsidl_entry.package_span = proto_span(value, file_path);
            }
            Rule::sdv_service_bundle => {
                vsidl_entry.service_bundle.push(convert_to_service_bundle(item, file_path)?);
            }
            Rule::some_ip_mapping => {
                vsidl_entry.some_ip_mapping.push(convert_to_some_ip_mapping(item, file_path)?);
            }
            Rule::someip_to_sdv => {
                vsidl_entry.someip_to_sdv.push(convert_to_someip_to_sdv(item, file_path)?);
            }
            Rule::sdv_to_someip => {
                vsidl_entry.sdv_to_someip.push(convert_to_sdv_to_someip(item, file_path)?);
            }
            Rule::vhal_mapping => {
                vsidl_entry.vhal_mapping.push(convert_to_vhal_mapping(item, file_path)?);
            }
            Rule::apex => {
                vsidl_entry.apex.push(convert_to_apex(item, file_path)?);
            }
            Rule::host => {
                vsidl_entry.host.push(convert_to_host(item, file_path)?);
            }
            Rule::extension => {
                vsidl_entry.extension.extend(convert_to_extension(item)?);
            }
            _ => (),
        }
    }

    Ok(vsidl_entry)
}

pub fn convert_to_service_bundle(pair: Pair<Rule>, file_path: &str) -> Result<ServiceBundle> {
    let mut bundle = ServiceBundle::new();
    bundle.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::service_bundle_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::service_bundle_body inside service_bundle".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::service_bundle_name_prop => {
                let inner = get_inner_pair(&item)?;
                bundle.name = unquote(inner.as_str());
                bundle.name_span = proto_span(inner, file_path);
            }
            Rule::publisher => {
                bundle.publisher.push(convert_to_publisher(item, file_path)?);
            }
            Rule::subscriber => {
                bundle.subscriber.push(convert_to_subscriber(item, file_path)?);
            }
            Rule::server => {
                bundle.server.push(convert_to_server(item, file_path)?);
            }
            Rule::client => {
                bundle.client.push(convert_to_client(item, file_path)?);
            }
            Rule::build_configuration => {
                bundle.build_cfg = Some(convert_to_build_configuration(item, file_path)?).into();
            }
            Rule::service_bundle_register_reflection_metadata => {
                let inner = get_inner_pair(&item)?;
                bundle.register_reflection_metadata = with_span(inner.as_str().parse(), &inner)?;
                bundle.register_reflection_metadata_span = proto_span(inner, file_path);
            }
            Rule::diagnostics_declaration => {
                bundle.diagnostics_declaration =
                    Some(convert_to_diagnostics_declaration(item, file_path)?).into();
            }
            Rule::extension => {
                bundle.extension.extend(convert_to_extension(item)?);
            }
            _ => (),
        }
    }

    Ok(bundle)
}

pub fn convert_to_publisher(pair: Pair<Rule>, file_path: &str) -> Result<Publisher> {
    let mut publisher = Publisher::new();
    publisher.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::publisher_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::publisher_body inside publisher".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::publisher_message => {
                let inner = get_inner_pair(&item)?;
                publisher.message = unquote(inner.as_str());
                publisher.message_span = proto_span(inner, file_path);
            }
            Rule::publisher_topic => {
                let inner = get_inner_pair(&item)?;
                publisher.topic.push(unquote(inner.as_str()));
                publisher.topic_span.push(proto_span(inner, file_path).unwrap());
            }
            Rule::publisher_channel => {
                let inner = get_inner_pair(&item)?;
                publisher.channel.push(unquote(inner.as_str()));
                publisher.channel_span.push(proto_span(inner, file_path).unwrap());
            }
            Rule::publisher_capacity => {
                let inner = get_inner_pair(&item)?;
                publisher.capacity = with_span(parse_string::<i64>(get_inner_str(&item)?), &item)?;
                publisher.capacity_span = proto_span(inner, file_path);
            }
            Rule::publisher_service_unit_name => {
                let inner = get_inner_pair(&item)?;
                publisher.service_unit_name = unquote(inner.as_str());
                publisher.service_unit_name_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(publisher)
}

pub fn convert_to_subscriber(pair: Pair<Rule>, file_path: &str) -> Result<Subscriber> {
    let mut subscriber = Subscriber::new();
    subscriber.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::subscriber_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::subscriber_body inside subscriber".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::subscriber_message => {
                let inner = get_inner_pair(&item)?;
                subscriber.message = unquote(inner.as_str());
                subscriber.message_span = proto_span(inner, file_path);
            }
            Rule::subscriber_topic => {
                let inner = get_inner_pair(&item)?;
                subscriber.topic.push(unquote(inner.as_str()));
                subscriber.topic_span.push(proto_span(inner, file_path).unwrap());
            }
            Rule::subscriber_channel => {
                let inner = get_inner_pair(&item)?;
                subscriber.channel.push(unquote(inner.as_str()));
                subscriber.channel_span.push(proto_span(inner, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(subscriber)
}

pub fn convert_to_server(pair: Pair<Rule>, file_path: &str) -> Result<Server> {
    let mut server = Server::new();
    server.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::server_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::server_body inside server".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::server_interface => {
                let inner = get_inner_pair(&item)?;
                server.service = unquote(inner.as_str());
                server.service_span = proto_span(inner, file_path);
            }
            Rule::server_service_unit_name => {
                let inner = get_inner_pair(&item)?;
                server.service_unit_name = unquote(inner.as_str());
                server.service_unit_name_span = proto_span(inner, file_path);
            }
            Rule::server_channel => {
                let inner = get_inner_pair(&item)?;
                server.channel = unquote(inner.as_str());
                server.channel_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(server)
}

pub fn convert_to_client(pair: Pair<Rule>, file_path: &str) -> Result<Client> {
    let mut client = Client::new();
    client.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::client_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::client_body inside client".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::client_interface => {
                let inner = get_inner_pair(&item)?;
                client.service = unquote(inner.as_str());
                client.service_span = proto_span(inner, file_path);
            }
            Rule::client_channel => {
                let inner = get_inner_pair(&item)?;
                client.channel = unquote(inner.as_str());
                client.channel_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(client)
}

pub fn convert_to_build_configuration(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<BuildConfiguration> {
    let mut build_cfg = BuildConfiguration::new();
    build_cfg.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::build_configuration_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::build_configuration_body inside build_configuration"
                    .to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::build_configuration_target_name => {
                let inner = get_inner_pair(&item)?;
                build_cfg.target_name = Some(unquote(inner.as_str()));
                build_cfg.target_name_span = proto_span(inner, file_path);
            }
            Rule::build_configuration_skip_codegen => {
                let inner = get_inner_pair(&item)?;
                build_cfg.skip_codegen = Some(with_span(inner.as_str().parse(), &inner)?);
                build_cfg.skip_codegen_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(build_cfg)
}

pub fn convert_to_apex(pair: Pair<Rule>, file_path: &str) -> Result<Apex> {
    let mut apex = Apex::new();
    apex.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::apex_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::apex_body inside apex".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::apex_name_prop => {
                let inner = get_inner_pair(&item)?;
                apex.name = unquote(inner.as_str());
                apex.name_span = proto_span(inner, file_path);
            }
            Rule::apex_prebuilt_etc => {
                let inner = get_inner_pair(&item)?;
                apex.prebuilt_etc.push(unquote(inner.as_str()));
                apex.prebuilt_etc_span.push(proto_span(inner, file_path).unwrap());
            }
            Rule::apex_service_bundle_manifest => {
                apex.service_bundle_manifest
                    .push(convert_to_apex_service_bundle_manifest(item, file_path)?);
            }
            _ => (),
        }
    }

    Ok(apex)
}

pub fn convert_to_apex_service_bundle_manifest(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<vsidl_v1::syntax::apex::ServiceBundleManifest> {
    let mut manifest = vsidl_v1::syntax::apex::ServiceBundleManifest::new();
    manifest.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::apex_service_bundle_manifest_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::apex_service_bundle_manifest_body inside service_bundle"
                    .to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::apex_service_bundle_manifest_name => {
                let inner = get_inner_pair(&item)?;
                manifest.name = unquote(inner.as_str());
                manifest.name_span = proto_span(inner, file_path);
            }
            Rule::apex_service_bundle_manifest_service_bundle => {
                let inner = get_inner_pair(&item)?;
                manifest.service_bundle = unquote(inner.as_str());
                manifest.service_bundle_span = proto_span(inner, file_path);
            }
            Rule::apex_service_bundle_manifest_version_number => {
                let inner = get_inner_pair(&item)?;
                manifest.version_number =
                    Some(with_span(parse_string::<i32>(inner.as_str()), &inner)?);
                manifest.version_number_span = proto_span(inner, file_path);
            }
            Rule::apex_service_bundle_manifest_version_name => {
                let inner = get_inner_pair(&item)?;
                manifest.version_name = Some(unquote(inner.as_str()));
                manifest.version_name_span = proto_span(inner, file_path);
            }
            Rule::apex_service_bundle_manifest_log_tag => {
                let inner = get_inner_pair(&item)?;
                manifest.log_tag = Some(unquote(inner.as_str()));
                manifest.log_tag_span = proto_span(inner, file_path);
            }
            Rule::apex_service_bundle_manifest_native_library => {
                let inner = get_inner_pair(&item)?;
                manifest.native_library = Some(unquote(inner.as_str()));
                manifest.native_library_span = proto_span(inner, file_path);
            }
            Rule::apex_service_bundle_manifest_native_library_path => {
                let inner = get_inner_pair(&item)?;
                manifest.native_library_path = Some(unquote(inner.as_str()));
                manifest.native_library_path_span = proto_span(inner, file_path);
            }
            Rule::apex_service_bundle_manifest_orchestration => {
                manifest.orchestration = MessageField::some(convert_to_resource(item, file_path)?);
            }
            Rule::apex_service_bundle_manifest_authz => {
                manifest.authz = MessageField::some(convert_to_resource(item, file_path)?);
            }
            Rule::apex_service_bundle_manifest_concal => {
                manifest.concal = MessageField::some(convert_to_resource(item, file_path)?);
            }
            Rule::apex_service_bundle_manifest_preferences => {
                manifest.preferences = MessageField::some(convert_to_resource(item, file_path)?);
            }
            Rule::apex_service_bundle_manifest_health => {
                manifest.health = MessageField::some(convert_to_resource(item, file_path)?);
            }
            Rule::apex_service_bundle_manifest_diagnostics => {
                manifest.diagnostics = MessageField::some(convert_to_resource(item, file_path)?);
            }
            Rule::apex_service_bundle_manifest_someip => {
                manifest.someip = MessageField::some(convert_to_resource(item, file_path)?);
            }
            Rule::apex_service_bundle_manifest_vsidl_schema => {
                manifest.vsidl_schema = MessageField::some(convert_to_resource(item, file_path)?);
            }
            Rule::apex_service_bundle_manifest_scheduling => {
                manifest.scheduling = MessageField::some(convert_to_resource(item, file_path)?);
            }
            Rule::apex_service_bundle_manifest_metadata => {
                manifest.metadata.push(convert_to_metadata(item, file_path)?);
            }
            _ => (),
        }
    }

    Ok(manifest)
}

pub fn convert_to_resource(pair: Pair<Rule>, file_path: &str) -> Result<Resource> {
    let mut resource = Resource::new();
    resource.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::resource_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::resource_body inside resource".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::resource_src => {
                let inner = get_inner_pair(&item)?;
                resource.src = Some(unquote(inner.as_str()));
                resource.src_span = proto_span(inner, file_path);
            }
            Rule::resource_dst => {
                let inner = get_inner_pair(&item)?;
                resource.dst = Some(unquote(inner.as_str()));
                resource.dst_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(resource)
}

pub fn convert_to_metadata(pair: Pair<Rule>, file_path: &str) -> Result<Metadata> {
    let mut metadata = Metadata::new();
    metadata.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::metadata_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::metadata_body inside metadata".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::metadata_key => {
                let inner = get_inner_pair(&item)?;
                metadata.key = unquote(inner.as_str());
                metadata.key_span = proto_span(inner, file_path);
            }
            Rule::metadata_value => {
                let inner = get_inner_pair(&item)?;
                metadata.value = unquote(inner.as_str());
                metadata.value_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(metadata)
}

pub fn convert_to_host(pair: Pair<Rule>, file_path: &str) -> Result<Host> {
    let mut host = Host::new();
    host.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::host_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::host_body inside host".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::host_name_prop => {
                let inner = get_inner_pair(&item)?;
                host.name = unquote(inner.as_str());
                host.name_span = proto_span(inner, file_path);
            }
            Rule::host_vm => {
                host.vm.push(convert_to_vm(item, file_path)?);
            }
            _ => (),
        }
    }

    Ok(host)
}

pub fn convert_to_any(_pair: Pair<Rule>) -> Result<Any> {
    let mut any = Any::new();
    any.type_url = "deprecated".to_string();
    // Placeholder value to indicate it was parsed but is deprecated
    any.value = b"deprecated".to_vec();
    Ok(any)
}

pub fn convert_to_extension(pair: Pair<Rule>) -> Result<Vec<Any>> {
    let mut extensions = Vec::new();
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::message_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::message_body inside extension".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    let mut has_regular_any = false;

    for item in body.clone().into_inner() {
        match item.as_rule() {
            Rule::any_message => {
                extensions.push(convert_to_any(item)?);
            }
            Rule::field | Rule::message_field => {
                has_regular_any = true;
            }
            _ => (),
        }
    }

    if has_regular_any {
        let mut any = Any::new();
        any.type_url = "deprecated".to_string();
        any.value = b"deprecated".to_vec();
        extensions.push(any);
    }

    Ok(extensions)
}

pub fn convert_to_vm(pair: Pair<Rule>, file_path: &str) -> Result<Vm> {
    let mut vm = Vm::new();
    vm.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::host_vm_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::host_vm_body inside vm".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::host_vm_name => {
                let inner = get_inner_pair(&item)?;
                vm.name = unquote(inner.as_str());
                vm.name_span = proto_span(inner, file_path);
            }
            Rule::host_vm_orchestration => {
                vm.orchestration =
                    MessageField::some(convert_to_vm_orchestration(item, file_path)?);
            }
            Rule::host_vm_service_bundle_instance => {
                vm.service_bundle_instance
                    .push(convert_to_service_bundle_instance(item, file_path)?);
            }
            _ => (),
        }
    }

    Ok(vm)
}

pub fn convert_to_vm_orchestration(pair: Pair<Rule>, file_path: &str) -> Result<Orchestration> {
    let mut orchestration = Orchestration::new();
    orchestration.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::vm_orchestration_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::vm_orchestration_body inside vm_orchestration".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::vm_orchestration_group => {
                orchestration.group.push(convert_to_group(item, file_path)?);
            }
            Rule::vm_orchestration_state => {
                orchestration.state.push(convert_to_vm_orchestration_state(item, file_path)?);
            }
            _ => (),
        }
    }

    Ok(orchestration)
}

pub fn convert_to_group(pair: Pair<Rule>, file_path: &str) -> Result<OrchestrationGroup> {
    let mut group = OrchestrationGroup::new();
    group.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::group_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::group_body inside group".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::group_name => {
                let inner = get_inner_pair(&item)?;
                group.name = unquote(inner.as_str());
                group.name_span = proto_span(inner, file_path);
            }
            Rule::group_subgroup => {
                let inner = get_inner_pair(&item)?;
                group.subgroup.push(unquote(inner.as_str()));
                group.subgroup_span.push(proto_span(inner, file_path).unwrap());
            }
            Rule::group_subgroup_of => {
                let inner = get_inner_pair(&item)?;
                group.subgroup_of.push(unquote(inner.as_str()));
                group.subgroup_of_span.push(proto_span(inner, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(group)
}

pub fn convert_to_vm_orchestration_state(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<OrchestrationState> {
    let mut state = OrchestrationState::new();
    state.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::vm_state_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::vm_state_body inside state".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::state_condition => {
                let inner = get_inner_pair(&item)?;
                state.condition = Some(unquote(inner.as_str()));
                state.condition_span = proto_span(inner, file_path);
            }
            Rule::state_groups_states => {
                state.groups_states =
                    MessageField::some(convert_to_groups_states(item, file_path)?);
            }
            _ => (),
        }
    }

    Ok(state)
}

pub fn convert_to_groups_states(pair: Pair<Rule>, file_path: &str) -> Result<GroupsStates> {
    let mut groups_states = GroupsStates::new();
    groups_states.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::states_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::states_body inside groups_states".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::states_destroy => {
                let inner = get_inner_pair(&item)?;
                groups_states.destroy.push(unquote(inner.as_str()));
                groups_states.destroy_span.push(proto_span(inner, file_path).unwrap());
            }
            Rule::states_start => {
                let inner = get_inner_pair(&item)?;
                groups_states.start.push(unquote(inner.as_str()));
                groups_states.start_span.push(proto_span(inner, file_path).unwrap());
            }
            Rule::states_create => {
                let inner = get_inner_pair(&item)?;
                groups_states.create.push(unquote(inner.as_str()));
                groups_states.create_span.push(proto_span(inner, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(groups_states)
}

pub fn convert_to_service_bundle_instance(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<ServiceBundleInstance> {
    let mut instance = ServiceBundleInstance::new();
    instance.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::service_bundle_instance_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message:
                    "Expected Rule::service_bundle_instance_body inside service_bundle_instance"
                        .to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::service_bundle_instance_service_bundle_manifest => {
                let inner = get_inner_pair(&item)?;
                instance.service_bundle_manifest = unquote(inner.as_str());
                instance.service_bundle_manifest_span = proto_span(inner, file_path);
            }
            Rule::service_bundle_instance_name => {
                let inner = get_inner_pair(&item)?;
                instance.name.push(unquote(inner.as_str()));
                instance.name_span.push(proto_span(inner, file_path).unwrap());
            }
            Rule::service_bundle_instance_group => {
                let inner = get_inner_pair(&item)?;
                instance.group.push(unquote(inner.as_str()));
                instance.group_span.push(proto_span(inner, file_path).unwrap());
            }
            Rule::service_bundle_instance_orchestration => {
                instance.orchestration =
                    MessageField::some(convert_to_instance_orchestration(item, file_path)?);
            }
            Rule::service_bundle_instance_health => {
                instance.health = MessageField::some(convert_to_health(item, file_path)?);
            }
            Rule::service_bundle_instance_qos => {
                instance.qos.push(convert_to_qos(item, file_path)?);
            }
            _ => (),
        }
    }

    Ok(instance)
}

pub fn convert_to_instance_orchestration(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<InstanceOrchestration> {
    let mut orchestration = InstanceOrchestration::new();
    orchestration.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::instance_orchestration_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::instance_orchestration_body inside instance_orchestration"
                    .to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::instance_orchestration_state => {
                orchestration.state.push(convert_to_instance_orchestration_state(item, file_path)?);
            }
            Rule::instance_orchestration_retries => {
                let inner = get_inner_pair(&item)?;
                orchestration.retries =
                    Some(with_span(parse_string::<i32>(inner.as_str()), &inner)?);
                orchestration.retries_span = proto_span(inner, file_path);
            }
            Rule::instance_orchestration_custom_mode => {
                let inner = get_inner_pair(&item)?;
                orchestration.custom_mode.push(unquote(inner.as_str()));
                orchestration.custom_mode_span.push(proto_span(inner, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(orchestration)
}

pub fn convert_to_instance_orchestration_state(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<InstanceOrchestrationState> {
    let mut state = InstanceOrchestrationState::new();
    state.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::instance_state_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::instance_state_body inside state".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::state_condition => {
                let inner = get_inner_pair(&item)?;
                state.condition = Some(unquote(inner.as_str()));
                state.condition_span = proto_span(inner, file_path);
            }
            Rule::state_instances_states => {
                state.instances_states =
                    MessageField::some(convert_to_instances_states(item, file_path)?);
            }
            _ => (),
        }
    }

    Ok(state)
}

pub fn convert_to_instances_states(pair: Pair<Rule>, file_path: &str) -> Result<InstancesStates> {
    let mut instances_states = InstancesStates::new();
    instances_states.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::states_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::states_body inside instances_states".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::states_destroy => {
                let inner = get_inner_pair(&item)?;
                instances_states.destroy.push(unquote(inner.as_str()));
                instances_states.destroy_span.push(proto_span(inner, file_path).unwrap());
            }
            Rule::states_start => {
                let inner = get_inner_pair(&item)?;
                instances_states.start.push(unquote(inner.as_str()));
                instances_states.start_span.push(proto_span(inner, file_path).unwrap());
            }
            Rule::states_create => {
                let inner = get_inner_pair(&item)?;
                instances_states.create.push(unquote(inner.as_str()));
                instances_states.create_span.push(proto_span(inner, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(instances_states)
}

pub fn convert_to_health(pair: Pair<Rule>, file_path: &str) -> Result<Health> {
    let mut health = Health::new();
    health.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::health_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::health_body inside health".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::health_initial_delay_ms => {
                let inner = get_inner_pair(&item)?;
                health.initial_delay_ms = with_span(parse_string::<u64>(inner.as_str()), &inner)?;
                health.initial_delay_ms_span = proto_span(inner, file_path);
            }
            Rule::health_period_ms => {
                let inner = get_inner_pair(&item)?;
                health.period_ms = with_span(parse_string::<u64>(inner.as_str()), &inner)?;
                health.period_ms_span = proto_span(inner, file_path);
            }
            Rule::health_num_periods => {
                let inner = get_inner_pair(&item)?;
                health.num_periods = with_span(parse_string::<u64>(inner.as_str()), &inner)?;
                health.num_periods_span = proto_span(inner, file_path);
            }
            Rule::health_task_duration_ms => {
                let inner = get_inner_pair(&item)?;
                health.task_duration_ms = with_span(parse_string::<u64>(inner.as_str()), &inner)?;
                health.task_duration_ms_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(health)
}

pub fn convert_to_qos(pair: Pair<Rule>, file_path: &str) -> Result<QualityOfService> {
    let mut qos = QualityOfService::new();
    qos.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::qos_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::qos_body inside qos".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::qos_topic_name => {
                let inner = get_inner_pair(&item)?;
                qos.topic = unquote(inner.as_str());
                qos.topic_span = proto_span(inner, file_path);
            }
            Rule::qos_config => {
                qos.config = MessageField::some(convert_to_qos_config(item.clone(), file_path)?);
                qos.config_span = proto_span(item, file_path);
            }
            _ => (),
        }
    }

    Ok(qos)
}

pub fn convert_to_qos_config(pair: Pair<Rule>, file_path: &str) -> Result<QualityOfServiceConfig> {
    let mut config = QualityOfServiceConfig::new();
    config.span = proto_span(pair.clone(), file_path);
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::qos_config_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::qos_config_body inside qos_config".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::qos_period_threshold_ms => {
                let value = get_inner_pair(&item)?;
                config.qos_period_threshold_ms =
                    Some(with_span(parse_string::<u64>(value.as_str()), &value)?);
                config.qos_period_threshold_ms_span = proto_span(value, file_path);
            }
            Rule::qos_latency_threshold_ms => {
                let value = get_inner_pair(&item)?;
                config.qos_latency_threshold_ms =
                    Some(with_span(parse_string::<u64>(value.as_str()), &value)?);
                config.qos_latency_threshold_ms_span = proto_span(value, file_path);
            }
            _ => (),
        }
    }

    Ok(config)
}

pub fn convert_to_diagnostics_declaration(
    pair: Pair<Rule>,
    _file_path: &str,
) -> Result<DiagnosticsDeclaration> {
    let mut diagnostics_declaration = DiagnosticsDeclaration::default();
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::diagnostics_declaration_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message:
                    "Expected Rule::diagnostics_declaration_body inside diagnostics_declaration"
                        .to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::diagnostics_data_item => {
                diagnostics_declaration.data_item.push(convert_to_diagnostics_data_item(item)?);
            }
            Rule::diagnostics_io_control => {
                diagnostics_declaration.io_control.push(convert_to_diagnostics_io_control(item)?);
            }
            Rule::diagnostics_routine => {
                diagnostics_declaration.routine.push(convert_to_diagnostics_routine(item)?);
            }
            Rule::diagnostics_event => {
                diagnostics_declaration.event.push(convert_to_diagnostics_event(item)?);
            }
            _ => (),
        }
    }

    Ok(diagnostics_declaration)
}

pub fn convert_to_diagnostics_data_item(
    pair: Pair<Rule>,
) -> Result<diagnostics_declaration::DataItem> {
    let mut data_item = diagnostics_declaration::DataItem::default();
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::diagnostics_data_item_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::diagnostics_data_item_body inside diagnostics_data_item"
                    .to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::diagnostics_data_item_id => {
                data_item.id = unquote(get_inner_str(&item)?);
            }
            Rule::diagnostics_data_item_message_name => {
                data_item.message_name = unquote(get_inner_str(&item)?);
            }
            Rule::diagnostics_data_item_is_writable => {
                data_item.is_writable = with_span(get_inner_str(&item)?.parse(), &item)?;
            }
            _ => (),
        }
    }

    Ok(data_item)
}

pub fn convert_to_diagnostics_io_control(
    pair: Pair<Rule>,
) -> Result<diagnostics_declaration::InputOutputControlData> {
    let mut io_control = diagnostics_declaration::InputOutputControlData::default();
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::diagnostics_io_control_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::diagnostics_io_control_body inside diagnostics_io_control"
                    .to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::diagnostics_io_control_id => {
                io_control.id = unquote(get_inner_str(&item)?);
            }
            Rule::diagnostics_io_control_message_name => {
                io_control.message_name = unquote(get_inner_str(&item)?);
            }
            _ => (),
        }
    }

    Ok(io_control)
}

pub fn convert_to_diagnostics_routine(
    pair: Pair<Rule>,
) -> Result<diagnostics_declaration::Routine> {
    let mut routine = diagnostics_declaration::Routine::default();
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::diagnostics_routine_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::diagnostics_routine_body inside diagnostics_routine"
                    .to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::diagnostics_routine_id => {
                routine.id = unquote(get_inner_str(&item)?);
            }
            Rule::diagnostics_routine_start => {
                let method_body = item
                    .clone()
                    .into_inner()
                    .find(|p| p.as_rule() == Rule::diagnostics_method_body)
                    .ok_or_else(|| {
                        anyhow!(DetailedError {
                            message: "Expected diagnostics_method_body".to_string(),
                            file_path: None,
                            span: Some((item.as_span().start(), item.as_span().end())),
                        })
                    })?;
                routine.start = MessageField::some(convert_to_diagnostics_method(method_body)?);
            }
            Rule::diagnostics_routine_stop => {
                let method_body = item
                    .clone()
                    .into_inner()
                    .find(|p| p.as_rule() == Rule::diagnostics_method_body)
                    .ok_or_else(|| {
                        anyhow!(DetailedError {
                            message: "Expected diagnostics_method_body".to_string(),
                            file_path: None,
                            span: Some((item.as_span().start(), item.as_span().end())),
                        })
                    })?;
                routine.stop = MessageField::some(convert_to_diagnostics_method(method_body)?);
            }
            Rule::diagnostics_routine_result => {
                let method_body = item
                    .clone()
                    .into_inner()
                    .find(|p| p.as_rule() == Rule::diagnostics_method_body)
                    .ok_or_else(|| {
                        anyhow!(DetailedError {
                            message: "Expected diagnostics_method_body".to_string(),
                            file_path: None,
                            span: Some((item.as_span().start(), item.as_span().end())),
                        })
                    })?;
                routine.result = MessageField::some(convert_to_diagnostics_method(method_body)?);
            }
            _ => (),
        }
    }

    Ok(routine)
}

pub fn convert_to_diagnostics_method(pair: Pair<Rule>) -> Result<DiagnosticsMethod> {
    let mut method = DiagnosticsMethod::default();
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::diagnostics_method_request => {
                method.request = unquote(get_inner_str(&item)?);
            }
            Rule::diagnostics_method_response => {
                method.response = unquote(get_inner_str(&item)?);
            }
            _ => (),
        }
    }

    Ok(method)
}

pub fn convert_to_diagnostics_event(pair: Pair<Rule>) -> Result<diagnostics_declaration::Event> {
    let mut event = diagnostics_declaration::Event::default();
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::diagnostics_event_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::diagnostics_event_body inside diagnostics_event"
                    .to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::diagnostics_event_id => {
                event.id = unquote(get_inner_str(&item)?);
            }
            Rule::diagnostics_event_extended_data_message_name => {
                event.extended_data_message_name = unquote(get_inner_str(&item)?);
            }
            Rule::diagnostics_event_fault_listener_mask => {
                event.fault_listener_mask =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
            }
            Rule::diagnostics_event_service_unit_name => {
                event.service_unit_name = unquote(get_inner_str(&item)?);
            }
            Rule::diagnostics_event_topic => {
                event.topic = unquote(get_inner_str(&item)?);
            }
            _ => (),
        }
    }

    Ok(event)
}

pub fn convert_to_some_ip_mapping(pair: Pair<Rule>, file_path: &str) -> Result<SomeIpMapping> {
    let mut mapping =
        SomeIpMapping { span: proto_span(pair.clone(), file_path), ..Default::default() };
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::some_ip_mapping_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::some_ip_mapping_body inside some_ip_mapping".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::some_ip_service_mapping => {
                let inner = item.clone();
                mapping.mapping_type = Some(some_ip_mapping::Mapping_type::SomeipServiceMapping(
                    convert_to_some_ip_service_mapping(inner, file_path)?,
                ));
                mapping.someip_service_mapping_span = proto_span(item, file_path);
            }
            Rule::some_ip_sdv_type_mapping => {
                let inner = item.clone();
                mapping.mapping_type = Some(some_ip_mapping::Mapping_type::SdvTypeMapping(
                    convert_to_some_ip_sdv_type_mapping(inner, file_path)?,
                ));
                mapping.sdv_type_mapping_span = proto_span(item, file_path);
            }
            _ => (),
        }
    }

    Ok(mapping)
}

pub fn convert_to_some_ip_service_mapping(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<some_ip_mapping::SomeIpServiceMapping> {
    let mut service_mapping = some_ip_mapping::SomeIpServiceMapping {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_service_id => {
                let inner = get_inner_pair(&item)?;
                service_mapping.someip_service_id =
                    with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
                service_mapping.someip_service_id_span = proto_span(inner, file_path);
            }
            Rule::some_ip_version_major => {
                let inner = get_inner_pair(&item)?;
                service_mapping.version_major =
                    with_span(parse_string::<u8>(get_inner_str(&item)?), &item)? as u32;
                service_mapping.version_major_span = proto_span(inner, file_path);
            }
            Rule::some_ip_version_minor => {
                let inner = get_inner_pair(&item)?;
                service_mapping.version_minor =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                service_mapping.version_minor_span = proto_span(inner, file_path);
            }
            Rule::some_ip_instance => {
                let inner = item.clone();
                service_mapping
                    .instance
                    .push(convert_to_some_ip_instance_mapping(inner, file_path)?);
                service_mapping.instance_span.push(proto_span(item, file_path).unwrap());
            }
            Rule::some_ip_instance_impl => {
                let inner = item.clone();
                service_mapping
                    .instance_impl
                    .push(convert_to_some_ip_instance_implementation(inner, file_path)?);
                service_mapping.instance_impl_span.push(proto_span(item, file_path).unwrap());
            }
            Rule::some_ip_sd_behavior => {
                let inner = get_inner_pair(&item)?;
                service_mapping.sd_behavior = match get_inner_str(&item)? {
                    "EXACT_OR_ANY_MINOR_VERSION" => {
                        Some(some_ip_service_mapping::SdVersionDrivenBehavior::EXACT_OR_ANY_MINOR_VERSION.into())
                    }
                    "MINIMUM_MINOR_VERSION" => Some(
                        some_ip_service_mapping::SdVersionDrivenBehavior::MINIMUM_MINOR_VERSION.into(),
                    ),
                    _ => Some(some_ip_service_mapping::SdVersionDrivenBehavior::UNKNOWN.into()),
                };
                service_mapping.sd_behavior_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(service_mapping)
}

pub fn convert_to_some_ip_sdv_type_mapping(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<some_ip_mapping::SdvTypeMapping> {
    let mut sdv_type_mapping = some_ip_mapping::SdvTypeMapping {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_sdv_type_mapping_unit_type => {
                let inner = get_inner_pair(&item)?; // some_ip_unit_type_ref
                sdv_type_mapping.unit_type =
                    MessageField::some(convert_to_some_ip_unit_type(inner, file_path)?);
                sdv_type_mapping.unit_type_span = proto_span(item, file_path);
            }
            Rule::some_ip_sdv_type_mapping_service_id => {
                let inner = get_inner_pair(&item)?;
                sdv_type_mapping.someip_service_id =
                    with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
                sdv_type_mapping.someip_service_id_span = proto_span(inner, file_path);
            }
            Rule::some_ip_sdv_type_mapping_version_major => {
                let inner = get_inner_pair(&item)?;
                sdv_type_mapping.version_major =
                    with_span(parse_string::<u8>(get_inner_str(&item)?), &item)? as u32;
                sdv_type_mapping.version_major_span = proto_span(inner, file_path);
            }
            Rule::some_ip_sdv_type_mapping_version_minor => {
                let inner = get_inner_pair(&item)?;
                sdv_type_mapping.version_minor =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                sdv_type_mapping.version_minor_span = proto_span(inner, file_path);
            }
            Rule::some_ip_sdv_offered_interface => {
                let inner = item.clone();
                sdv_type_mapping.interface_type =
                    Some(sdv_type_mapping::Interface_type::OfferedInterface(
                        convert_to_some_ip_sdv_rpc_interface(inner, file_path)?,
                    ));
                sdv_type_mapping.offered_interface_span = proto_span(item, file_path);
            }
            Rule::some_ip_offered_topic => {
                let inner = item.clone();
                sdv_type_mapping.interface_type =
                    Some(sdv_type_mapping::Interface_type::OfferedTopic(
                        convert_to_some_ip_offered_topic(inner, file_path)?,
                    ));
                sdv_type_mapping.offered_topic_span = proto_span(item, file_path);
            }
            Rule::some_ip_service_unit_mapping => {
                let inner = item.clone();
                sdv_type_mapping
                    .service_unit_mapping
                    .push(convert_to_some_ip_service_unit_mapping(inner, file_path)?);
                sdv_type_mapping
                    .service_unit_mapping_span
                    .push(proto_span(item, file_path).unwrap());
            }
            Rule::some_ip_service_oriented_mapping => {
                let inner = item.clone();
                sdv_type_mapping.service_oriented_mapping = MessageField::some(
                    convert_to_some_ip_service_oriented_mapping(inner, file_path)?,
                );
                sdv_type_mapping.service_oriented_mapping_span = proto_span(item, file_path);
            }
            _ => (),
        }
    }

    Ok(sdv_type_mapping)
}

pub fn convert_to_some_ip_instance_mapping(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<some_ip_mapping::SomeIpInstanceMapping> {
    let mut instance_mapping = some_ip_mapping::SomeIpInstanceMapping {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_instance_id => {
                let inner = get_inner_pair(&item)?;
                instance_mapping.instance_id =
                    with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
                instance_mapping.instance_id_span = proto_span(inner, file_path);
            }
            Rule::some_ip_sdv_service_unit_parameterization_block => {
                let mut key = 0;
                let mut value = String::new();
                for sub_item in item.into_inner() {
                    match sub_item.as_rule() {
                        Rule::some_ip_sdv_service_unit_parameterization_block_key => {
                            key = with_span(
                                parse_string::<u32>(get_inner_str(&sub_item)?),
                                &sub_item,
                            )?;
                            instance_mapping
                                .sdv_service_unit_parameterization_span
                                .insert(key, proto_span(sub_item, file_path).unwrap());
                        }
                        Rule::some_ip_sdv_service_unit_parameterization_block_value => {
                            value = unquote(get_inner_str(&sub_item)?);
                        }
                        _ => (),
                    }
                }
                instance_mapping.sdv_service_unit_parameterization.insert(key, value);
            }
            Rule::some_ip_sdv_topic_parameterization_block => {
                let mut key = 0;
                let mut value = some_ip_instance_mapping::SdvTopicParameters::new();
                for sub_item in item.into_inner() {
                    match sub_item.as_rule() {
                        Rule::some_ip_sdv_topic_parameterization_block_key => {
                            key = with_span(
                                parse_string::<u32>(get_inner_str(&sub_item)?),
                                &sub_item,
                            )?;
                            instance_mapping
                                .sdv_topic_parameterization_span
                                .insert(key, proto_span(sub_item, file_path).unwrap());
                        }
                        Rule::some_ip_sdv_topic_parameterization_block_value => {
                            let inner = get_inner_pair(&sub_item)?; // sdv_topic_parameters_ref
                            value = convert_to_sdv_topic_parameters(inner, file_path)?;
                        }
                        _ => (),
                    }
                }
                instance_mapping.sdv_topic_parameterization.insert(key, value);
            }
            _ => (),
        }
    }

    Ok(instance_mapping)
}

pub fn convert_to_sdv_topic_parameters(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<some_ip_instance_mapping::SdvTopicParameters> {
    let mut sdv_topic_parameters = some_ip_instance_mapping::SdvTopicParameters {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_sdv_topic => {
                let inner = get_inner_pair(&item)?;
                sdv_topic_parameters.topic = unquote(get_inner_str(&item)?);
                sdv_topic_parameters.topic_span = proto_span(inner, file_path);
            }
            Rule::some_ip_capacity => {
                let inner = get_inner_pair(&item)?;
                sdv_topic_parameters.capacity =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                sdv_topic_parameters.capacity_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(sdv_topic_parameters)
}

pub fn convert_to_some_ip_instance_implementation(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<some_ip_mapping::SomeIpInstanceImplementation> {
    let mut instance_impl = some_ip_mapping::SomeIpInstanceImplementation {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_offered_interface => {
                let inner = item.clone();
                instance_impl.interface_type =
                    Some(some_ip_instance_implementation::Interface_type::OfferedInterface(
                        convert_to_some_ip_rpc_interface(inner, file_path)?,
                    ));
                instance_impl.offered_interface_span = proto_span(item, file_path);
            }
            Rule::some_ip_offered_event => {
                let inner = item.clone();
                instance_impl.interface_type =
                    Some(some_ip_instance_implementation::Interface_type::OfferedEvent(
                        convert_to_some_ip_event(inner, file_path)?,
                    ));
                instance_impl.offered_event_span = proto_span(item, file_path);
            }
            _ => (),
        }
    }

    Ok(instance_impl)
}

pub fn convert_to_some_ip_rpc_interface(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<some_ip_instance_implementation::RpcInterface> {
    let mut rpc_interface = some_ip_instance_implementation::RpcInterface {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_offered_interface_sdv_unit_type => {
                let inner = get_inner_pair(&item)?;
                rpc_interface.sdv_unit_type =
                    MessageField::some(convert_to_some_ip_unit_type(inner, file_path)?);
                rpc_interface.sdv_unit_type_span = proto_span(item, file_path);
            }
            Rule::some_ip_service_unit => {
                let inner = get_inner_pair(&item)?;
                rpc_interface.service_unit =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                rpc_interface.service_unit_span = proto_span(inner, file_path);
            }
            Rule::some_ip_method => {
                let inner = item.clone();
                rpc_interface
                    .method
                    .push(convert_to_some_ip_request_response_method(inner, file_path)?);
                rpc_interface.method_span.push(proto_span(item, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(rpc_interface)
}

pub fn convert_to_some_ip_unit_type(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<some_ip_mapping::UnitType> {
    let mut unit_type = some_ip_mapping::UnitType {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_unit_type_ref_package_name => {
                let inner = get_inner_pair(&item)?;
                unit_type.package_name = unquote(get_inner_str(&item)?);
                unit_type.package_name_span = proto_span(inner, file_path);
            }
            Rule::some_ip_unit_type_ref_service_bundle_name => {
                let inner = get_inner_pair(&item)?;
                unit_type.service_bundle_name = unquote(get_inner_str(&item)?);
                unit_type.service_bundle_name_span = proto_span(inner, file_path);
            }
            Rule::some_ip_unit_type_ref_type_name => {
                let inner = get_inner_pair(&item)?;
                unit_type.type_name = unquote(get_inner_str(&item)?);
                unit_type.type_name_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(unit_type)
}

pub fn convert_to_some_ip_request_response_method(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<rpc_interface::RequestResponseMethod> {
    let mut method = rpc_interface::RequestResponseMethod {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_method_procedure => {
                let inner = get_inner_pair(&item)?;
                method.procedure = unquote(get_inner_str(&item)?);
                method.procedure_span = proto_span(inner, file_path);
            }
            Rule::some_ip_method_method_id => {
                let inner = get_inner_pair(&item)?;
                method.method_id =
                    with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
                method.method_id_span = proto_span(inner, file_path);
            }
            Rule::request_payload_mapping => {
                let inner = get_inner_pair(&item)?; // some_ip_struct_body
                method.request_payload_mapping =
                    MessageField::some(convert_to_some_ip_struct(inner, file_path)?);
                method.request_payload_mapping_span = proto_span(item, file_path);
            }
            Rule::response_payload_mapping => {
                let inner = get_inner_pair(&item)?; // some_ip_struct_body
                method.response_payload_mapping =
                    MessageField::some(convert_to_some_ip_struct(inner, file_path)?);
                method.response_payload_mapping_span = proto_span(item, file_path);
            }
            _ => (),
        }
    }

    Ok(method)
}

pub fn convert_to_some_ip_event(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<some_ip_instance_implementation::Event> {
    let mut event = some_ip_instance_implementation::Event {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_offered_event_group_id => {
                let inner = get_inner_pair(&item)?;
                event.group_id =
                    with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
                event.group_id_span = proto_span(inner, file_path);
            }
            Rule::some_ip_offered_event_event_id => {
                let inner = get_inner_pair(&item)?;
                event.event_id =
                    with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
                event.event_id_span = proto_span(inner, file_path);
            }
            Rule::some_ip_simple_event => {
                let inner = item.clone();
                event.event_type = Some(event::Event_type::SimpleEvent(
                    convert_to_some_ip_simple_event(inner, file_path)?,
                ));
                event.simple_event_span = proto_span(item, file_path);
            }
            Rule::some_ip_group_event => {
                let inner = item.clone();
                event.event_type = Some(event::Event_type::GroupEvent(
                    convert_to_some_ip_group_event(inner, file_path)?,
                ));
                event.group_event_span = proto_span(item, file_path);
            }
            _ => (),
        }
    }

    Ok(event)
}

pub fn convert_to_some_ip_simple_event(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<event::SimpleEvent> {
    let mut simple_event =
        event::SimpleEvent { span: proto_span(pair.clone(), file_path), ..Default::default() };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_simple_event_sdv_unit_type => {
                let inner = get_inner_pair(&item)?;
                simple_event.sdv_unit_type =
                    MessageField::some(convert_to_some_ip_unit_type(inner, file_path)?);
                simple_event.sdv_unit_type_span = proto_span(item, file_path);
            }
            Rule::some_ip_simple_event_service_unit => {
                let inner = get_inner_pair(&item)?;
                simple_event.service_unit =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                simple_event.service_unit_span = proto_span(inner, file_path);
            }
            Rule::some_ip_simple_event_type_definition => {
                let inner = get_inner_pair(&item)?; // struct_body
                simple_event.type_definition =
                    MessageField::some(convert_to_some_ip_struct(inner, file_path)?);
                simple_event.type_definition_span = proto_span(item, file_path);
            }
            Rule::some_ip_simple_event_message_translation_mode => {
                let inner = get_inner_pair(&item)?;
                simple_event.message_translation_mode = match get_inner_str(&item)? {
                    "DYNAMIC_LIBRARY" => {
                        Some(event::simple_event::MessageTranslationMode::DYNAMIC_LIBRARY.into())
                    }
                    "INTERPRET_AS_BYTES" => {
                        Some(event::simple_event::MessageTranslationMode::INTERPRET_AS_BYTES.into())
                    }
                    _ => Some(event::simple_event::MessageTranslationMode::REFLECTION.into()),
                };
                simple_event.message_translation_mode_span = proto_span(inner, file_path);
            }
            Rule::some_ip_simple_event_topic => {
                let inner = get_inner_pair(&item)?;
                simple_event.topic = with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                simple_event.topic_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(simple_event)
}

pub fn convert_to_some_ip_group_event(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<event::GroupEvent> {
    let mut group_event =
        event::GroupEvent { span: proto_span(pair.clone(), file_path), ..Default::default() };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_group_event_type_definition => {
                let inner = get_inner_pair(&item)?; // struct_body
                group_event.type_definition =
                    MessageField::some(convert_to_some_ip_struct(inner, file_path)?);
                group_event.type_definition_span = proto_span(item, file_path);
            }
            Rule::some_ip_event_part => {
                let inner = item.clone();
                group_event.event_part.push(convert_to_some_ip_group_event_part(inner, file_path)?);
                group_event.event_part_span.push(proto_span(item, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(group_event)
}

pub fn convert_to_some_ip_group_event_part(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<event::GroupEventPart> {
    let mut group_event_part =
        event::GroupEventPart { span: proto_span(pair.clone(), file_path), ..Default::default() };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_event_part_sdv_unit_type => {
                let inner = get_inner_pair(&item)?;
                group_event_part.sdv_unit_type =
                    MessageField::some(convert_to_some_ip_unit_type(inner, file_path)?);
                group_event_part.sdv_unit_type_span = proto_span(item, file_path);
            }
            Rule::some_ip_event_part_service_unit => {
                let inner = get_inner_pair(&item)?;
                group_event_part.service_unit =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                group_event_part.service_unit_span = proto_span(inner, file_path);
            }
            Rule::some_ip_event_part_field_name_mapping => {
                let mut key = String::new();
                let mut value = String::new();
                let mut key_span = None;
                let inner_body = item.clone();
                for sub_item in inner_body.into_inner() {
                    if let Rule::some_ip_map_entry_str_str = sub_item.as_rule() {
                        for entry_part in sub_item.into_inner() {
                            match entry_part.as_rule() {
                                Rule::some_ip_map_entry_key => {
                                    key = unquote(get_inner_str(&entry_part)?);
                                    key_span = proto_span(entry_part, file_path).into();
                                }
                                Rule::some_ip_map_entry_value => {
                                    value = unquote(get_inner_str(&entry_part)?);
                                }
                                _ => (),
                            }
                        }
                    }
                }
                group_event_part.field_name_mapping.insert(key.clone(), value);
                if let Some(s) = key_span {
                    group_event_part.field_name_mapping_span.insert(key, s.unwrap());
                }
            }
            Rule::some_ip_event_part_topic => {
                let inner = get_inner_pair(&item)?;
                group_event_part.topic =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                group_event_part.topic_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(group_event_part)
}

pub fn convert_to_some_ip_sdv_rpc_interface(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<sdv_type_mapping::RpcInterface> {
    let mut rpc_interface = sdv_type_mapping::RpcInterface {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        if let Rule::some_ip_sdv_method = item.as_rule() {
            let inner = item.clone();
            rpc_interface.method.push(convert_to_some_ip_sdv_method(inner, file_path)?);
            rpc_interface.method_span.push(proto_span(item, file_path).unwrap());
        }
    }

    Ok(rpc_interface)
}

pub fn convert_to_some_ip_sdv_method(pair: Pair<Rule>, file_path: &str) -> Result<Method> {
    let mut method = Method { span: proto_span(pair.clone(), file_path), ..Default::default() };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_sdv_method_procedure => {
                let inner = get_inner_pair(&item)?;
                method.procedure = unquote(get_inner_str(&item)?);
                method.procedure_span = proto_span(inner, file_path);
            }
            Rule::some_ip_sdv_method_method_id => {
                let inner = get_inner_pair(&item)?;
                method.method_id =
                    with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
                method.method_id_span = proto_span(inner, file_path);
            }
            Rule::request_payload_mapping => {
                let inner = get_inner_pair(&item)?;
                method.request_payload_mapping =
                    MessageField::some(convert_to_some_ip_struct(inner, file_path)?);
                method.request_payload_mapping_span = proto_span(item, file_path);
            }
            Rule::response_payload_mapping => {
                let inner = get_inner_pair(&item)?;
                method.response_payload_mapping =
                    MessageField::some(convert_to_some_ip_struct(inner, file_path)?);
                method.response_payload_mapping_span = proto_span(item, file_path);
            }
            _ => (),
        }
    }

    Ok(method)
}

pub fn convert_to_some_ip_offered_topic(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<sdv_type_mapping::Topic> {
    let mut topic =
        sdv_type_mapping::Topic { span: proto_span(pair.clone(), file_path), ..Default::default() };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_offered_topic_type_definition => {
                let inner = get_inner_pair(&item)?;
                topic.type_definition =
                    MessageField::some(convert_to_some_ip_struct(inner, file_path)?);
                topic.type_definition_span = proto_span(item, file_path);
            }
            Rule::some_ip_simple_mapping => {
                let inner = item.clone();
                topic.topic_mapping = Some(topic::Topic_mapping::SimpleMapping(
                    convert_to_some_ip_simple_topic_mapping(inner, file_path)?,
                ));
                topic.simple_mapping_span = proto_span(item, file_path);
            }
            Rule::some_ip_offered_topic_someip_ff_methods => {
                let inner = get_inner_pair(&item)?;
                topic.topic_mapping = Some(topic::Topic_mapping::SomeipFfMethods(with_span(
                    get_inner_str(&item)?.parse(),
                    &item,
                )?));
                topic.someip_ff_methods_span = proto_span(inner, file_path);
            }
            Rule::some_ip_multipub_topic_info => {
                let inner = item.clone();
                topic.multipub_topic_info =
                    MessageField::some(convert_to_some_ip_multipub_topic_info(inner, file_path)?);
                topic.multipub_topic_info_span = proto_span(item, file_path);
            }
            _ => (),
        }
    }

    Ok(topic)
}

pub fn convert_to_some_ip_simple_topic_mapping(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<topic::SimpleTopicMapping> {
    let mut mapping = topic::SimpleTopicMapping {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_simple_mapping_group_id => {
                let inner = get_inner_pair(&item)?;
                mapping.group_id =
                    with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
                mapping.group_id_span = proto_span(inner, file_path);
            }
            Rule::some_ip_simple_mapping_event_id => {
                let inner = get_inner_pair(&item)?;
                mapping.event_id =
                    with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
                mapping.event_id_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(mapping)
}

pub fn convert_to_some_ip_multipub_topic_info(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<topic::MultipubTopicInfo> {
    let mut info = topic::MultipubTopicInfo {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        if let Rule::some_ip_multipub_topic_info_someip_instance_id = item.as_rule() {
            let inner = get_inner_pair(&item)?;
            info.someip_instance_id =
                with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
            info.someip_instance_id_span = proto_span(inner, file_path);
        }
    }

    Ok(info)
}

pub fn convert_to_some_ip_service_unit_mapping(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<sdv_type_mapping::SdvServiceUnitMapping> {
    let mut mapping = sdv_type_mapping::SdvServiceUnitMapping {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_service_unit_mapping_service_unit_id => {
                let inner = get_inner_pair(&item)?; // service_unit_id_block
                mapping.service_unit_id =
                    MessageField::some(convert_to_some_ip_service_unit_id(inner, file_path)?);
                mapping.service_unit_id_span = proto_span(item, file_path);
            }
            Rule::some_ip_service_unit_mapping_instance_id => {
                let inner = get_inner_pair(&item)?;
                mapping.instance_id =
                    with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
                mapping.instance_id_span = proto_span(inner, file_path);
            }
            Rule::some_ip_fire_and_forget_method => {
                let inner = item.clone();
                mapping
                    .fire_and_forget_method
                    .push(convert_to_some_ip_ff_method(inner, file_path)?);
                mapping.fire_and_forget_method_span.push(proto_span(item, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(mapping)
}

pub fn convert_to_some_ip_service_unit_id(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<sdv_type_mapping::ServiceUnitId> {
    let mut id = sdv_type_mapping::ServiceUnitId {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_service_unit_id_vm_name => {
                let inner = get_inner_pair(&item)?;
                id.vm_name = Some(unquote(get_inner_str(&item)?));
                id.vm_name_span = proto_span(inner, file_path);
            }
            Rule::some_ip_service_unit_id_package_name => {
                let inner = get_inner_pair(&item)?;
                id.package_name = unquote(get_inner_str(&item)?);
                id.package_name_span = proto_span(inner, file_path);
            }
            Rule::some_ip_service_unit_id_service_bundle_name => {
                let inner = get_inner_pair(&item)?;
                id.service_bundle_name = unquote(get_inner_str(&item)?);
                id.service_bundle_name_span = proto_span(inner, file_path);
            }
            Rule::some_ip_service_unit_id_service_instance_name => {
                let inner = get_inner_pair(&item)?;
                id.service_instance_name = Some(unquote(get_inner_str(&item)?));
                id.service_instance_name_span = proto_span(inner, file_path);
            }
            Rule::some_ip_service_unit_id_service_unit_name => {
                let inner = get_inner_pair(&item)?;
                id.service_unit_name = unquote(get_inner_str(&item)?);
                id.service_unit_name_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(id)
}

pub fn convert_to_some_ip_ff_method(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<sdv_type_mapping::SomeIpFFMethod> {
    let mut method = sdv_type_mapping::SomeIpFFMethod {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_fire_and_forget_method_service_id => {
                let inner = get_inner_pair(&item)?;
                method.service_id =
                    with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
                method.service_id_span = proto_span(inner, file_path);
            }
            Rule::some_ip_fire_and_forget_method_instance_id => {
                let inner = get_inner_pair(&item)?;
                method.instance_id =
                    with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
                method.instance_id_span = proto_span(inner, file_path);
            }
            Rule::some_ip_fire_and_forget_method_version_major => {
                let inner = get_inner_pair(&item)?;
                method.version_major =
                    with_span(parse_string::<u8>(get_inner_str(&item)?), &item)? as u32;
                method.version_major_span = proto_span(inner, file_path);
            }
            Rule::some_ip_fire_and_forget_method_version_minor => {
                let inner = get_inner_pair(&item)?;
                method.version_minor =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                method.version_minor_span = proto_span(inner, file_path);
            }
            Rule::some_ip_fire_and_forget_method_method_id => {
                let inner = get_inner_pair(&item)?;
                method.method_id =
                    with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
                method.method_id_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(method)
}

pub fn convert_to_some_ip_service_oriented_mapping(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<ServiceOrientedMapping> {
    let mut som =
        ServiceOrientedMapping { span: proto_span(pair.clone(), file_path), ..Default::default() };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_rpc_interface_mapping => {
                let inner = item.clone();
                som.soa_mapping_type =
                    Some(service_oriented_mapping::Soa_mapping_type::RpcInterfaceMapping(
                        convert_to_some_ip_rpc_interface_mapping(inner, file_path)?,
                    ));
                som.rpc_interface_mapping_span = proto_span(item, file_path);
            }
            Rule::some_ip_publication_mapping => {
                let inner = item.clone();
                som.soa_mapping_type =
                    Some(service_oriented_mapping::Soa_mapping_type::PublicationMapping(
                        convert_to_some_ip_publication_mapping(inner, file_path)?,
                    ));
                som.publication_mapping_span = proto_span(item, file_path);
            }
            _ => (),
        }
    }

    Ok(som)
}

pub fn convert_to_some_ip_rpc_interface_mapping(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<RpcInterfaceMapping> {
    let mut mapping =
        RpcInterfaceMapping { span: proto_span(pair.clone(), file_path), ..Default::default() };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_sdv_offered_interface => {
                let inner = item.clone();
                mapping.offered_interface =
                    MessageField::some(convert_to_some_ip_sdv_rpc_interface(inner, file_path)?);
                mapping.offered_interface_span = proto_span(item, file_path);
            }
            Rule::some_ip_rpc_channel_mapping => {
                let inner = item.clone();
                mapping
                    .rpc_channel_mapping
                    .push(convert_to_some_ip_rpc_channel_mapping(inner, file_path)?);
                mapping.rpc_channel_mapping_span.push(proto_span(item, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(mapping)
}

pub fn convert_to_some_ip_rpc_channel_mapping(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<rpc_interface_mapping::RpcChannelMapping> {
    let mut mapping = rpc_interface_mapping::RpcChannelMapping {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_rpc_channel_mapping_channel => {
                let inner = get_inner_pair(&item)?;
                mapping.channel = unquote(get_inner_str(&item)?);
                mapping.channel_span = proto_span(inner, file_path);
            }
            Rule::some_ip_rpc_channel_mapping_instance_id => {
                let inner = get_inner_pair(&item)?;
                mapping.instance_id =
                    with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
                mapping.instance_id_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(mapping)
}

pub fn convert_to_some_ip_publication_mapping(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<PublicationMapping> {
    let mut mapping =
        PublicationMapping { span: proto_span(pair.clone(), file_path), ..Default::default() };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_topic_mapping => {
                let inner = item.clone();
                mapping.topic_mapping.push(convert_to_some_ip_topic_mapping(inner, file_path)?);
                mapping.topic_mapping_span.push(proto_span(item, file_path).unwrap());
            }
            Rule::some_ip_offered_topic => {
                let inner = item.clone();
                mapping.offered_topic =
                    MessageField::some(convert_to_some_ip_offered_topic(inner, file_path)?);
                mapping.offered_topic_span = proto_span(item, file_path);
            }
            _ => (),
        }
    }

    Ok(mapping)
}

pub fn convert_to_some_ip_topic_mapping(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<publication_mapping::TopicMapping> {
    let mut mapping = publication_mapping::TopicMapping {
        span: proto_span(pair.clone(), file_path),
        ..Default::default()
    };
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_topic_mapping_topic => {
                let inner = get_inner_pair(&item)?;
                mapping.topic = unquote(get_inner_str(&item)?);
                mapping.topic_span = proto_span(inner, file_path);
            }
            Rule::some_ip_topic_mapping_instance_id => {
                let inner = get_inner_pair(&item)?;
                mapping.instance_id =
                    with_span(parse_string::<u16>(get_inner_str(&item)?), &item)? as u32;
                mapping.instance_id_span = proto_span(inner, file_path);
            }
            Rule::some_ip_fire_and_forget_method => {
                let inner = item.clone();
                mapping
                    .fire_and_forget_method
                    .push(convert_to_some_ip_ff_method(inner, file_path)?);
                mapping.fire_and_forget_method_span.push(proto_span(item, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(mapping)
}

pub fn convert_to_some_ip_some_ip_type(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<someip_type::SomeIpType> {
    let mut someip_type = someip_type::SomeIpType::default();
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_type_someip_primitive => {
                let _inner = get_inner_pair(&item)?;
                someip_type.someip_type =
                    Some(some_ip_type::Someip_type::SomeipPrimitive(match get_inner_str(&item)? {
                        "BOOL" => some_ip_type::SomeIpPrimitive::BOOL.into(),
                        "INT8" => some_ip_type::SomeIpPrimitive::INT8.into(),
                        "INT16" => some_ip_type::SomeIpPrimitive::INT16.into(),
                        "INT32" => some_ip_type::SomeIpPrimitive::INT32.into(),
                        "INT64" => some_ip_type::SomeIpPrimitive::INT64.into(),
                        "UINT8" => some_ip_type::SomeIpPrimitive::UINT8.into(),
                        "UINT16" => some_ip_type::SomeIpPrimitive::UINT16.into(),
                        "UINT32" => some_ip_type::SomeIpPrimitive::UINT32.into(),
                        "UINT64" => some_ip_type::SomeIpPrimitive::UINT64.into(),
                        "FLOAT32" => some_ip_type::SomeIpPrimitive::FLOAT32.into(),
                        "FLOAT64" => some_ip_type::SomeIpPrimitive::FLOAT64.into(),
                        _ => some_ip_type::SomeIpPrimitive::UNKNOWN_TYPE.into(),
                    }));
            }
            Rule::some_ip_string_body => {
                let inner = item.clone();
                someip_type.someip_type = Some(some_ip_type::Someip_type::SomeipString(
                    convert_to_some_ip_string(inner, file_path)?,
                ));
            }
            Rule::some_ip_array_body => {
                let inner = item.clone();
                someip_type.someip_type = Some(some_ip_type::Someip_type::SomeipArray(
                    convert_to_some_ip_array(inner, file_path)?,
                ));
            }
            Rule::some_ip_struct_body => {
                let inner = item.clone();
                someip_type.someip_type = Some(some_ip_type::Someip_type::SomeipStruct(
                    convert_to_some_ip_struct(inner, file_path)?,
                ));
            }
            _ => (),
        }
    }

    Ok(someip_type)
}

pub fn convert_str_to_length_field_size(
    s: &str,
) -> ::protobuf::EnumOrUnknown<some_ip_type::LengthFieldSize> {
    match s {
        "ONE" => some_ip_type::LengthFieldSize::ONE.into(),
        "TWO" => some_ip_type::LengthFieldSize::TWO.into(),
        "FOUR" => some_ip_type::LengthFieldSize::FOUR.into(),
        "ZERO" => some_ip_type::LengthFieldSize::ZERO.into(),
        _ => some_ip_type::LengthFieldSize::UNSPECIFIED_SIZE.into(),
    }
}

pub fn convert_to_some_ip_string(
    pair: Pair<Rule>,
    _file_path: &str,
) -> Result<some_ip_type::SomeIpString> {
    let mut s = some_ip_type::SomeIpString::default();
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_string_body_fixed_length => {
                s.string_length = Some(some_ip_string::String_length::FixedLength(with_span(
                    parse_string::<u32>(get_inner_str(&item)?),
                    &item,
                )?));
            }
            Rule::some_ip_string_body_length_field_size => {
                s.string_length = Some(some_ip_string::String_length::LengthFieldSize(
                    convert_str_to_length_field_size(get_inner_str(&item)?),
                ));
            }
            Rule::some_ip_string_body_string_encoding => {
                s.string_encoding = match get_inner_str(&item)? {
                    "UTF_8" => some_ip_string::StringEncoding::UTF_8.into(),
                    "UTF_16_BE" => some_ip_string::StringEncoding::UTF_16_BE.into(),
                    "UTF_16_LE" => some_ip_string::StringEncoding::UTF_16_LE.into(),
                    _ => some_ip_string::StringEncoding::UNSPECIFIED_ENCODING.into(),
                };
            }
            _ => (),
        }
    }

    Ok(s)
}

pub fn convert_to_some_ip_array(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<some_ip_type::SomeIpArray> {
    let mut a = some_ip_type::SomeIpArray::default();
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_array_body_fixed_length => {
                a.array_length = Some(some_ip_array::Array_length::FixedLength(with_span(
                    parse_string::<u32>(get_inner_str(&item)?),
                    &item,
                )?));
            }
            Rule::some_ip_array_body_length_field_size => {
                a.array_length = Some(some_ip_array::Array_length::LengthFieldSize(
                    convert_str_to_length_field_size(get_inner_str(&item)?),
                ));
            }
            Rule::some_ip_array_type => {
                let inner = get_inner_pair(&item)?; // some_ip_type
                a.array_type =
                    MessageField::some(convert_to_some_ip_some_ip_type(inner, file_path)?);
            }
            _ => (),
        }
    }

    Ok(a)
}

pub fn convert_to_some_ip_struct(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<some_ip_type::SomeIpStruct> {
    let mut s = some_ip_type::SomeIpStruct::default();
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_struct_body_length_field_size => {
                s.length_field_size = Some(convert_str_to_length_field_size(get_inner_str(&item)?));
            }
            Rule::some_ip_struct_field => {
                let inner = item.clone();
                s.field.push(convert_to_some_ip_struct_field(inner, file_path)?);
            }
            _ => (),
        }
    }

    Ok(s)
}

pub fn convert_to_some_ip_struct_field(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<some_ip_struct::SomeIpStructField> {
    let mut f = some_ip_struct::SomeIpStructField::default();
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::some_ip_struct_field_data_tag => {
                f.data_tag = Some(with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?);
            }
            Rule::some_ip_struct_field_field_name => {
                f.field_name = unquote(get_inner_str(&item)?);
            }
            Rule::some_ip_struct_field_type => {
                let inner = get_inner_pair(&item)?; // some_ip_type
                f.field_type =
                    MessageField::some(convert_to_some_ip_some_ip_type(inner, file_path)?);
            }
            _ => (),
        }
    }

    Ok(f)
}

pub fn convert_to_vhal_mapping(pair: Pair<Rule>, file_path: &str) -> Result<VhalMapping> {
    let mut mapping = VhalMapping::default();
    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::vhal_mapping_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::vhal_mapping_body inside vhal_mapping.".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::vhal_vehicle_property => {
                mapping.property =
                    MessageField::some(convert_to_vhal_vehicle_property(item, file_path)?);
            }
            Rule::vhal_data_source => {
                mapping.source = MessageField::some(convert_to_vhal_data_source(item, file_path)?);
            }
            Rule::vhal_area_mapping => {
                mapping.area_mapping.push(convert_to_vhal_area_mapping(item, file_path)?);
            }
            _ => (),
        }
    }

    Ok(mapping)
}

pub fn convert_to_vhal_vehicle_property(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<VhalVehicleProperty> {
    let mut property = VhalVehicleProperty::default();
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::vhal_vehicle_prop_config => {
                let inner = get_inner_pair(&item)?; // prop_config_body
                property.prop_config =
                    MessageField::some(convert_to_vhal_vehicle_prop_config(inner, file_path)?);
            }
            Rule::vhal_vehicle_default_value => {
                let inner = get_inner_pair(&item)?; // default_value_body
                property.default_value =
                    MessageField::some(convert_to_vhal_default_value(inner, file_path)?);
            }
            Rule::vhal_vehicle_default_area_config => {
                let inner = get_inner_pair(&item)?; // area_config_body
                property.default_area_config =
                    MessageField::some(convert_to_vhal_vehicle_area_config(inner, file_path)?);
            }
            _ => (),
        }
    }

    Ok(property)
}

pub fn convert_to_vhal_data_source(pair: Pair<Rule>, _file_path: &str) -> Result<VhalDataSource> {
    let mut data_source = VhalDataSource::default();
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::vhal_data_source_unit_type => {
                data_source.unit_type = unquote(get_inner_str(&item)?);
            }
            Rule::vhal_data_source_action => {
                data_source.action = match get_inner_str(&item)? {
                    "ACTION_SUBSCRIBE" => VhalSdvAction::ACTION_SUBSCRIBE.into(),
                    "ACTION_PUBLISH" => VhalSdvAction::ACTION_PUBLISH.into(),
                    _ => VhalSdvAction::ACTION_UNSPECIFIED.into(),
                };
            }
            Rule::vhal_data_source_field_path => {
                data_source.field_path = unquote(get_inner_str(&item)?);
            }
            Rule::vhal_data_source_status_field_path => {
                data_source.status_field_path = unquote(get_inner_str(&item)?);
            }
            _ => (),
        }
    }

    Ok(data_source)
}

pub fn convert_to_vhal_area_mapping(pair: Pair<Rule>, file_path: &str) -> Result<VhalAreaMapping> {
    let mut area_mapping = VhalAreaMapping::default();
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::vhal_area_mapping_area => {
                let inner = get_inner_pair(&item)?; // property_area_body
                area_mapping.area =
                    MessageField::some(convert_to_vhal_property_area(inner, file_path)?);
            }
            Rule::vhal_area_mapping_publication_instance => {
                area_mapping.publication_instance = unquote(get_inner_str(&item)?);
            }
            _ => (),
        }
    }

    Ok(area_mapping)
}

pub fn convert_to_vhal_property_area(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<VhalPropertyArea> {
    let mut property_area = VhalPropertyArea::default();
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::vhal_property_area_config => {
                let inner = get_inner_pair(&item)?; // area_config_body
                property_area.area_config =
                    MessageField::some(convert_to_vhal_vehicle_area_config(inner, file_path)?);
            }
            Rule::vhal_property_area_default_value => {
                let inner = get_inner_pair(&item)?; // default_value_body
                property_area.default_value =
                    MessageField::some(convert_to_vhal_default_value(inner, file_path)?);
            }
            _ => (),
        }
    }

    Ok(property_area)
}

pub fn convert_to_vhal_default_value(
    pair: Pair<Rule>,
    _file_path: &str,
) -> Result<VhalDefaultValue> {
    let mut default_value = VhalDefaultValue::default();
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::vhal_default_value_string_value => {
                default_value.string_value = unquote(get_inner_str(&item)?);
            }
            Rule::vhal_default_value_bytes_value => {
                default_value.bytes_value = unquote(get_inner_str(&item)?).into_bytes();
            }
            Rule::vhal_default_value_int32_values => {
                default_value
                    .int32_values
                    .push(with_span(parse_string::<i32>(get_inner_str(&item)?), &item)?);
            }
            Rule::vhal_default_value_int64_values => {
                default_value
                    .int64_values
                    .push(with_span(parse_string::<i64>(get_inner_str(&item)?), &item)?);
            }
            Rule::vhal_default_value_float_values => {
                default_value
                    .float_values
                    .push(with_span(parse_string::<f32>(get_inner_str(&item)?), &item)?);
            }
            _ => (),
        }
    }

    Ok(default_value)
}

pub fn convert_to_vhal_vehicle_prop_config(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<VehiclePropConfig> {
    let mut prop_config = VehiclePropConfig::default();
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::vhal_vehicle_prop_config_prop => {
                prop_config.prop = with_span(parse_string::<i32>(get_inner_str(&item)?), &item)?;
            }
            Rule::vhal_vehicle_prop_config_access => {
                prop_config.access = match get_inner_str(&item)? {
                    "READ" => VehiclePropertyAccess::READ.into(),
                    "WRITE" => VehiclePropertyAccess::WRITE.into(),
                    "READ_WRITE" => VehiclePropertyAccess::READ_WRITE.into(),
                    _ => VehiclePropertyAccess::NONE.into(),
                };
            }
            Rule::vhal_vehicle_prop_config_change_mode => {
                prop_config.change_mode = match get_inner_str(&item)? {
                    "ON_CHANGE" => VehiclePropertyChangeMode::ON_CHANGE.into(),
                    "CONTINUOUS" => VehiclePropertyChangeMode::CONTINUOUS.into(),
                    _ => VehiclePropertyChangeMode::STATIC.into(),
                };
            }
            Rule::vhal_vehicle_prop_config_area_configs => {
                let inner = get_inner_pair(&item)?; // area_config_body
                prop_config
                    .area_configs
                    .push(convert_to_vhal_vehicle_area_config(inner, file_path)?);
            }
            Rule::vhal_vehicle_prop_config_config_array => {
                prop_config
                    .config_array
                    .push(with_span(parse_string::<i32>(get_inner_str(&item)?), &item)?);
            }
            Rule::vhal_vehicle_prop_config_config_string => {
                prop_config.config_string = unquote(get_inner_str(&item)?).into_bytes();
            }
            Rule::vhal_vehicle_prop_config_min_sample_rate => {
                prop_config.min_sample_rate =
                    with_span(parse_string::<f32>(get_inner_str(&item)?), &item)?;
            }
            Rule::vhal_vehicle_prop_config_max_sample_rate => {
                prop_config.max_sample_rate =
                    with_span(parse_string::<f32>(get_inner_str(&item)?), &item)?;
            }
            _ => (),
        }
    }

    Ok(prop_config)
}

pub fn convert_to_vhal_vehicle_area_config(
    pair: Pair<Rule>,
    _file_path: &str,
) -> Result<VehicleAreaConfig> {
    let mut area_config = VehicleAreaConfig::default();
    for item in pair.into_inner() {
        match item.as_rule() {
            Rule::vhal_vehicle_area_config_area_id => {
                area_config.area_id = with_span(parse_string::<i32>(get_inner_str(&item)?), &item)?;
            }
            Rule::vhal_vehicle_area_config_min_int32_value => {
                area_config.min_int32_value =
                    with_span(parse_string::<i32>(get_inner_str(&item)?), &item)?;
            }
            Rule::vhal_vehicle_area_config_max_int32_value => {
                area_config.max_int32_value =
                    with_span(parse_string::<i32>(get_inner_str(&item)?), &item)?;
            }
            Rule::vhal_vehicle_area_config_min_int64_value => {
                area_config.min_int64_value =
                    with_span(parse_string::<i64>(get_inner_str(&item)?), &item)?;
            }
            Rule::vhal_vehicle_area_config_max_int64_value => {
                area_config.max_int64_value =
                    with_span(parse_string::<i64>(get_inner_str(&item)?), &item)?;
            }
            Rule::vhal_vehicle_area_config_min_float_value => {
                area_config.min_float_value =
                    with_span(parse_string::<f32>(get_inner_str(&item)?), &item)?;
            }
            Rule::vhal_vehicle_area_config_max_float_value => {
                area_config.max_float_value =
                    with_span(parse_string::<f32>(get_inner_str(&item)?), &item)?;
            }
            Rule::vhal_vehicle_area_config_supported_enum_values => {
                area_config
                    .supported_enum_values
                    .push(with_span(parse_string::<i64>(get_inner_str(&item)?), &item)?);
            }
            Rule::vhal_vehicle_area_config_access => {
                area_config.access = match get_inner_str(&item)? {
                    "READ" => VehiclePropertyAccess::READ.into(),
                    "WRITE" => VehiclePropertyAccess::WRITE.into(),
                    "READ_WRITE" => VehiclePropertyAccess::READ_WRITE.into(),
                    _ => VehiclePropertyAccess::NONE.into(),
                };
            }
            Rule::vhal_vehicle_area_config_support_variable_update_rate => {
                area_config.support_variable_update_rate =
                    with_span(get_inner_str(&item)?.parse(), &item)?;
            }
            _ => (),
        }
    }

    Ok(area_config)
}

pub fn convert_str_to_sd_mode(
    s: &str,
) -> ::protobuf::EnumOrUnknown<vsidl_v1::broker_config::SdMode> {
    match s {
        "SD_MODE_EXACT_OR_ANY_MINOR_VERSION" | "EXACT_OR_ANY_MINOR_VERSION" => {
            vsidl_v1::broker_config::SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION.into()
        }
        "SD_MODE_MINIMUM_MINOR_VERSION" | "MINIMUM_MINOR_VERSION" => {
            vsidl_v1::broker_config::SdMode::SD_MODE_MINIMUM_MINOR_VERSION.into()
        }
        _ => vsidl_v1::broker_config::SdMode::SD_MODE_UNKNOWN.into(),
    }
}

pub fn convert_to_someip_to_sdv(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<id_mapping::SomeIpToSdv> {
    let mut service_mapping = id_mapping::SomeIpToSdv::new();
    service_mapping.span = proto_span(pair.clone(), file_path);

    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::someip_to_sdv_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::someip_to_sdv_body inside someip_to_sdv".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::someip_service_id_field => {
                let inner = get_inner_pair(&item)?;
                service_mapping.service_id =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                service_mapping.service_id_span = proto_span(inner, file_path);
            }
            Rule::someip_major_version_field => {
                let inner = get_inner_pair(&item)?;
                service_mapping.major_version =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                service_mapping.major_version_span = proto_span(inner, file_path);
            }
            Rule::someip_minor_version_field => {
                let inner = get_inner_pair(&item)?;
                service_mapping.minor_version =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                service_mapping.minor_version_span = proto_span(inner, file_path);
            }
            Rule::someip_instance_id_field => {
                let inner = get_inner_pair(&item)?;
                service_mapping.instance_id =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                service_mapping.instance_id_span = proto_span(inner, file_path);
            }
            Rule::someip_to_sdv_sd_mode => {
                let inner = get_inner_pair(&item)?;
                service_mapping.sd_mode = ::std::option::Option::Some(convert_str_to_sd_mode(
                    &unquote(inner.as_str().trim()),
                ));
                service_mapping.sd_mode_span = proto_span(inner, file_path);
            }
            Rule::someip_to_sdv_event => {
                let inner = item.clone();
                service_mapping.event.push(convert_to_someip_event_mapping(inner, file_path)?);
                service_mapping.event_span.push(proto_span(item, file_path).unwrap());
            }
            Rule::someip_to_sdv_server => {
                let inner = item.clone();
                service_mapping.server.push(convert_to_someip_rpc_mapping(inner, file_path)?);
                service_mapping.server_span.push(proto_span(item, file_path).unwrap());
            }
            Rule::someip_to_sdv_splittable_event => {
                let inner = item.clone();
                service_mapping
                    .splittable_event
                    .push(convert_to_someip_splittable_event(inner, file_path)?);
                service_mapping.splittable_event_span.push(proto_span(item, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(service_mapping)
}

pub fn convert_to_someip_event_mapping(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<id_mapping::some_ip_to_sdv::EventMapping> {
    let mut event_mapping = id_mapping::some_ip_to_sdv::EventMapping::new();
    event_mapping.span = proto_span(pair.clone(), file_path);

    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::someip_to_sdv_event_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::someip_to_sdv_event_body inside someip_to_sdv_event"
                    .to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::someip_to_sdv_event_source => {
                let inner = item.clone();
                event_mapping.source =
                    MessageField::some(convert_to_someip_event_source(inner, file_path)?);
                event_mapping.source_span = proto_span(item, file_path);
            }
            Rule::someip_publisher => {
                let inner = item.clone();
                event_mapping.publisher =
                    MessageField::some(convert_to_someip_publisher(inner, file_path)?);
                event_mapping.publisher_span = proto_span(item, file_path);
            }
            _ => (),
        }
    }

    Ok(event_mapping)
}

pub fn convert_to_someip_publisher(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<id_mapping::some_ip_to_sdv::Publisher> {
    let mut publisher = id_mapping::some_ip_to_sdv::Publisher::new();
    publisher.span = proto_span(pair.clone(), file_path);

    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::someip_publisher_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::someip_publisher_body inside publisher".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::publisher_message => {
                let inner = get_inner_pair(&item)?;
                publisher.message = unquote(inner.as_str());
                publisher.message_span = proto_span(inner, file_path);
            }
            Rule::publisher_topic => {
                let inner = get_inner_pair(&item)?;
                publisher.topic = unquote(inner.as_str());
                publisher.topic_span = proto_span(inner, file_path);
            }
            Rule::publisher_capacity => {
                let inner = get_inner_pair(&item)?;
                publisher.capacity = with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                publisher.capacity_span = proto_span(inner, file_path);
            }
            Rule::publisher_service_unit_name => {
                let inner = get_inner_pair(&item)?;
                publisher.service_unit_name = ::std::option::Option::Some(unquote(inner.as_str()));
                publisher.service_unit_name_span = proto_span(inner, file_path);
            }
            Rule::someip_publisher_message_mapping => {
                let inner = get_inner_pair(&item)?;
                publisher.message_mapping = ::std::option::Option::Some(unquote(inner.as_str()));
                publisher.message_mapping_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(publisher)
}

pub fn convert_to_someip_event_source(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<id_mapping::some_ip_to_sdv::EventSource> {
    let mut source = id_mapping::some_ip_to_sdv::EventSource::new();
    source.span = proto_span(pair.clone(), file_path);

    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::someip_event_source_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::someip_event_source_body inside source".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::someip_group_id_field => {
                let inner = get_inner_pair(&item)?;
                source.group_id = with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                source.group_id_span = proto_span(inner, file_path);
            }
            Rule::someip_event_id_field => {
                let inner = get_inner_pair(&item)?;
                source.event_id = with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                source.event_id_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(source)
}

pub fn convert_to_someip_rpc_mapping(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<id_mapping::some_ip_to_sdv::RpcMapping> {
    let mut rpc_mapping = id_mapping::some_ip_to_sdv::RpcMapping::new();
    rpc_mapping.span = proto_span(pair.clone(), file_path);

    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::someip_to_sdv_server_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::someip_to_sdv_server_body inside someip_to_sdv_server"
                    .to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::someip_rpc_service => {
                let inner = get_inner_pair(&item)?;
                rpc_mapping.service = unquote(inner.as_str());
                rpc_mapping.service_span = proto_span(inner, file_path);
            }
            Rule::someip_rpc_channel => {
                let inner = get_inner_pair(&item)?;
                rpc_mapping.channel = unquote(inner.as_str());
                rpc_mapping.channel_span = proto_span(inner, file_path);
            }
            Rule::someip_rpc_method => {
                let inner = item.clone();
                rpc_mapping.method.push(convert_to_someip_method_mapping(inner, file_path)?);
                rpc_mapping.method_span.push(proto_span(item, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(rpc_mapping)
}

pub fn convert_to_someip_method_mapping(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<id_mapping::MethodMapping> {
    let mut method_mapping = id_mapping::MethodMapping::new();
    method_mapping.span = proto_span(pair.clone(), file_path);

    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::someip_rpc_method_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::someip_rpc_method_body inside method".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::someip_rpc_method_id => {
                let inner = get_inner_pair(&item)?;
                method_mapping.id = with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                method_mapping.id_span = proto_span(inner, file_path);
            }
            Rule::someip_rpc_method_name => {
                let inner = get_inner_pair(&item)?;
                method_mapping.name = unquote(inner.as_str());
                method_mapping.name_span = proto_span(inner, file_path);
            }
            Rule::someip_rpc_method_service_arg_mapping => {
                let inner = get_inner_pair(&item)?;
                method_mapping.service_arg_mapping =
                    ::std::option::Option::Some(unquote(inner.as_str()));
                method_mapping.service_arg_mapping_span = proto_span(inner, file_path);
            }
            Rule::someip_rpc_method_service_return_mapping => {
                let inner = get_inner_pair(&item)?;
                method_mapping.service_return_mapping =
                    ::std::option::Option::Some(unquote(inner.as_str()));
                method_mapping.service_return_mapping_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(method_mapping)
}

pub fn convert_to_someip_splittable_event(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<id_mapping::some_ip_to_sdv::SplittableEvent> {
    let mut splittable_event = id_mapping::some_ip_to_sdv::SplittableEvent::new();
    splittable_event.span = proto_span(pair.clone(), file_path);

    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::someip_splittable_event_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::someip_splittable_event_body inside splittable_event"
                    .to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::someip_splittable_event_source => {
                let inner = item.clone();
                splittable_event.source =
                    MessageField::some(convert_to_someip_event_source(inner, file_path)?);
                splittable_event.source_span = proto_span(item, file_path);
            }
            Rule::someip_splittable_event_event_message => {
                let inner = get_inner_pair(&item)?;
                splittable_event.event_message = unquote(inner.as_str());
                splittable_event.event_message_span = proto_span(inner, file_path);
            }
            Rule::someip_publisher => {
                let inner = item.clone();
                splittable_event.publisher.push(convert_to_someip_publisher(inner, file_path)?);
                splittable_event.publisher_span.push(proto_span(item, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(splittable_event)
}

pub fn convert_to_sdv_to_someip(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<id_mapping::SdvToSomeIp> {
    let mut broker_mapping = id_mapping::SdvToSomeIp::new();
    broker_mapping.span = proto_span(pair.clone(), file_path);

    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::sdv_to_someip_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::sdv_to_someip_body inside sdv_to_someip".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::someip_subscriber => {
                let inner = item.clone();
                broker_mapping
                    .subscriber
                    .push(convert_to_someip_subscriber_mapping(inner, file_path)?);
                broker_mapping.subscriber_span.push(proto_span(item, file_path).unwrap());
            }
            Rule::someip_client => {
                let inner = item.clone();
                broker_mapping.client.push(convert_to_someip_client_mapping(inner, file_path)?);
                broker_mapping.client_span.push(proto_span(item, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(broker_mapping)
}

pub fn convert_to_someip_subscriber_mapping(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<id_mapping::sdv_to_some_ip::TopicToSomeIpMapping> {
    let mut mapping = id_mapping::sdv_to_some_ip::TopicToSomeIpMapping::new();
    mapping.span = proto_span(pair.clone(), file_path);

    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::someip_subscriber_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::someip_subscriber_body inside subscriber".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::subscriber_message => {
                let inner = get_inner_pair(&item)?;
                mapping.message = unquote(inner.as_str());
                mapping.message_span = proto_span(inner, file_path);
            }
            Rule::subscriber_topic => {
                let inner = get_inner_pair(&item)?;
                mapping.topic = unquote(inner.as_str());
                mapping.topic_span = proto_span(inner, file_path);
            }
            Rule::someip_subscriber_message_mapping => {
                let inner = get_inner_pair(&item)?;
                mapping.message_mapping = ::std::option::Option::Some(unquote(inner.as_str()));
                mapping.message_mapping_span = proto_span(inner, file_path);
            }
            Rule::someip_subscriber_someip_event => {
                let inner = item.clone();
                mapping.event = MessageField::some(convert_to_someip_event_body(inner, file_path)?);
                mapping.event_span = proto_span(item, file_path);
            }
            Rule::someip_subscriber_someip_ff_trigger => {
                let inner = item.clone();
                mapping.ff_trigger.push(convert_to_someip_ff_trigger_body(inner, file_path)?);
                mapping.ff_trigger_span.push(proto_span(item, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(mapping)
}

pub fn convert_to_someip_event_body(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<id_mapping::sdv_to_some_ip::topic_to_some_ip_mapping::SomeIpEvent> {
    let mut event = id_mapping::sdv_to_some_ip::topic_to_some_ip_mapping::SomeIpEvent::new();
    event.span = proto_span(pair.clone(), file_path);

    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::someip_event_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::someip_event_body inside someip_event".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::someip_service_id_field => {
                let inner = get_inner_pair(&item)?;
                event.service_id = with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                event.service_id_span = proto_span(inner, file_path);
            }
            Rule::someip_major_version_field => {
                let inner = get_inner_pair(&item)?;
                event.major_version = with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                event.major_version_span = proto_span(inner, file_path);
            }
            Rule::someip_minor_version_field => {
                let inner = get_inner_pair(&item)?;
                event.minor_version = with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                event.minor_version_span = proto_span(inner, file_path);
            }
            Rule::someip_instance_id_field => {
                let inner = get_inner_pair(&item)?;
                event.instance_id = with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                event.instance_id_span = proto_span(inner, file_path);
            }
            Rule::someip_group_id_field => {
                let inner = get_inner_pair(&item)?;
                event.group_id = with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                event.group_id_span = proto_span(inner, file_path);
            }
            Rule::someip_event_id_field => {
                let inner = get_inner_pair(&item)?;
                event.event_id = with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                event.event_id_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(event)
}

pub fn convert_to_someip_ff_trigger_body(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<id_mapping::sdv_to_some_ip::topic_to_some_ip_mapping::FireAndForgetMethod> {
    let mut ff_method =
        id_mapping::sdv_to_some_ip::topic_to_some_ip_mapping::FireAndForgetMethod::new();
    ff_method.span = proto_span(pair.clone(), file_path);

    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::someip_ff_trigger_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::someip_ff_trigger_body inside someip_ff_trigger"
                    .to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::someip_service_id_field => {
                let inner = get_inner_pair(&item)?;
                ff_method.service_id =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                ff_method.service_id_span = proto_span(inner, file_path);
            }
            Rule::someip_major_version_field => {
                let inner = get_inner_pair(&item)?;
                ff_method.major_version =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                ff_method.major_version_span = proto_span(inner, file_path);
            }
            Rule::someip_minor_version_field => {
                let inner = get_inner_pair(&item)?;
                ff_method.minor_version =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                ff_method.minor_version_span = proto_span(inner, file_path);
            }
            Rule::someip_instance_id_field => {
                let inner = get_inner_pair(&item)?;
                ff_method.instance_id =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                ff_method.instance_id_span = proto_span(inner, file_path);
            }
            Rule::someip_method_id_field => {
                let inner = get_inner_pair(&item)?;
                ff_method.method_id = with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                ff_method.method_id_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(ff_method)
}

pub fn convert_to_someip_client_mapping(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<id_mapping::sdv_to_some_ip::ChannelToSomeIpMapping> {
    let mut mapping = id_mapping::sdv_to_some_ip::ChannelToSomeIpMapping::new();
    mapping.span = proto_span(pair.clone(), file_path);

    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::someip_client_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::someip_client_body inside client".to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::someip_rpc_service => {
                let inner = get_inner_pair(&item)?;
                mapping.service = unquote(inner.as_str());
                mapping.service_span = proto_span(inner, file_path);
            }
            Rule::someip_rpc_channel => {
                let inner = get_inner_pair(&item)?;
                mapping.channel = unquote(inner.as_str());
                mapping.channel_span = proto_span(inner, file_path);
            }
            Rule::someip_client_service_instance => {
                let inner = item.clone();
                mapping.service_instance =
                    MessageField::some(convert_to_someip_service_instance(inner, file_path)?);
                mapping.service_instance_span = proto_span(item, file_path);
            }
            Rule::someip_rpc_method => {
                let inner = item.clone();
                mapping.method.push(convert_to_someip_method_mapping(inner, file_path)?);
                mapping.method_span.push(proto_span(item, file_path).unwrap());
            }
            _ => (),
        }
    }

    Ok(mapping)
}

pub fn convert_to_someip_service_instance(
    pair: Pair<Rule>,
    file_path: &str,
) -> Result<id_mapping::sdv_to_some_ip::channel_to_some_ip_mapping::SomeIpServiceInstance> {
    let mut instance =
        id_mapping::sdv_to_some_ip::channel_to_some_ip_mapping::SomeIpServiceInstance::new();
    instance.span = proto_span(pair.clone(), file_path);

    let body = pair
        .clone()
        .into_inner()
        .find(|inner_pair| inner_pair.as_rule() == Rule::someip_service_instance_body)
        .ok_or_else(|| {
            anyhow!(DetailedError {
                message: "Expected Rule::someip_service_instance_body inside service_instance"
                    .to_string(),
                file_path: None,
                span: Some((pair.as_span().start(), pair.as_span().end())),
            })
        })?;

    for item in body.into_inner() {
        match item.as_rule() {
            Rule::someip_service_id_field => {
                let inner = get_inner_pair(&item)?;
                instance.service_id = with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                instance.service_id_span = proto_span(inner, file_path);
            }
            Rule::someip_major_version_field => {
                let inner = get_inner_pair(&item)?;
                instance.major_version =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                instance.major_version_span = proto_span(inner, file_path);
            }
            Rule::someip_minor_version_field => {
                let inner = get_inner_pair(&item)?;
                instance.minor_version =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                instance.minor_version_span = proto_span(inner, file_path);
            }
            Rule::someip_instance_id_field => {
                let inner = get_inner_pair(&item)?;
                instance.instance_id =
                    with_span(parse_string::<u32>(get_inner_str(&item)?), &item)?;
                instance.instance_id_span = proto_span(inner, file_path);
            }
            _ => (),
        }
    }

    Ok(instance)
}

#[cfg(test)]
mod test {
    use crate::converter;
    use crate::vsidl_parser::{Rule, VsidlParser};
    use pest::Parser;
    use vsidl_v1_common::visitors::span_clear_visitor::SpanClearVisitor;
    use vsidl_v1_common::visitors::visitor_mut::AstNodeMut;
    const FILE_PATH: &str = "test.vsidl";

    #[test]
    fn test_vsidl_entry_is_correctly_converted() {
        // GIVEN a VSIDL file with all AST node types
        let vsidl_content =
            std::fs::read_to_string("tests_vsidl_v1/vsidl/all_ast_node_types.vsidl").unwrap();

        // WHEN parsing the file
        let parsed_file = VsidlParser::parse(Rule::vsidl_file, &vsidl_content)
            .unwrap_or_else(|e| panic!("failed to parse vsidl file: {}", e));

        let vsidl_entry =
            converter::convert_to_vsidl_entry(parsed_file.into_iter().next().unwrap(), FILE_PATH)
                .unwrap();

        // THEN the package is correct
        assert_eq!(vsidl_entry.package, "sdv.test");

        // THEN the service bundle is correct
        assert_eq!(vsidl_entry.service_bundle.len(), 1);

        let service_bundle = &vsidl_entry.service_bundle[0];
        assert_eq!(service_bundle.name, "AllAstNodeTypes");

        // THEN the publishers are correct
        assert_eq!(service_bundle.publisher.len(), 2);
        assert_eq!(service_bundle.publisher[0].message, "Pressure");
        assert_eq!(service_bundle.publisher[0].topic, vec!["one"]);
        assert_eq!(service_bundle.publisher[0].channel, vec!["ONE"]);
        assert_eq!(service_bundle.publisher[1].message, "Pressure");
        assert_eq!(service_bundle.publisher[1].topic, vec!["two"]);
        assert_eq!(service_bundle.publisher[1].channel, vec!["TWO"]);

        // THEN the subscribers are correct
        assert_eq!(service_bundle.subscriber.len(), 1);
        assert_eq!(service_bundle.subscriber[0].message, "Pressure");
        assert_eq!(service_bundle.subscriber[0].topic, vec!["two"]);
        assert_eq!(service_bundle.subscriber[0].channel, vec!["TWO"]);

        // THEN the servers are correct
        assert_eq!(service_bundle.server.len(), 1);
        assert_eq!(service_bundle.server[0].service, "PlaceholderRpc");

        // THEN the clients are correct
        assert_eq!(service_bundle.client.len(), 1);
        assert_eq!(service_bundle.client[0].service, "PlaceholderRpc");

        // THEN the build configuration is correct
        assert!(service_bundle.build_cfg.is_some());

        let build_cfg = service_bundle.build_cfg.as_ref().unwrap();
        assert_eq!(build_cfg.target_name, Some("my_custom_target_name".to_string()));

        // THEN the apex is correct
        assert_eq!(vsidl_entry.apex.len(), 1);

        let apex = &vsidl_entry.apex[0];
        assert_eq!(apex.name, "com.android.sdv.example");
        assert_eq!(apex.service_bundle_manifest.len(), 2);
        assert_eq!(apex.service_bundle_manifest[0].name, "TireZoneController");
        assert_eq!(apex.service_bundle_manifest[1].name, "TireAnalytics");
        assert_eq!(apex.service_bundle_manifest[1].version_number, Some(2));
        assert_eq!(apex.service_bundle_manifest[1].version_name, Some("2.7.0-beta".to_string()));
        assert_eq!(apex.service_bundle_manifest[1].log_tag, Some("ta-bundle".to_string()));
        assert_eq!(
            apex.service_bundle_manifest[1].native_library_path,
            Some("lib/libtpms_service.so".to_string())
        );

        let manifest = &apex.service_bundle_manifest[1];
        assert_eq!(
            manifest.orchestration.as_ref().unwrap().src,
            Some("configs/orch.textproto".to_string())
        );
        assert_eq!(
            manifest.orchestration.as_ref().unwrap().dst,
            Some("etc/orch_config.textproto".to_string())
        );
        assert_eq!(manifest.metadata.len(), 2);
        assert_eq!(manifest.metadata[0].key, "manufacturer");
        assert_eq!(manifest.metadata[0].value, "Google");

        // THEN the host is correct
        assert_eq!(vsidl_entry.host.len(), 1);

        let host = &vsidl_entry.host[0];
        assert_eq!(host.name, "TireMonitoringSystem");
        assert_eq!(host.vm.len(), 2);

        let vm0 = &host.vm[0];
        assert_eq!(vm0.name, "ZoneController");
        assert_eq!(vm0.orchestration.as_ref().unwrap().group.len(), 2);
        assert_eq!(vm0.orchestration.as_ref().unwrap().group[1].name, "CriticalInstances");
        assert_eq!(
            vm0.orchestration.as_ref().unwrap().group[1].subgroup_of,
            vec!["AllInstances", "OtherServices"]
        );
        assert_eq!(vm0.service_bundle_instance.len(), 1);

        let sbi = &vm0.service_bundle_instance[0];
        assert_eq!(sbi.service_bundle_manifest, "TireZoneController");
        assert_eq!(sbi.name, vec!["tpms_driver", "tpms_driver2", "tpms_driver3"]);
        assert_eq!(sbi.group, vec!["CriticalInstances", "OtherServices"]);
        assert_eq!(sbi.orchestration.as_ref().unwrap().retries, Some(2));
        assert_eq!(sbi.health.as_ref().unwrap().period_ms, 200);

        let vm1 = &host.vm[1];
        assert_eq!(vm1.name, "AnalyticsController");
        assert_eq!(vm1.service_bundle_instance.len(), 2);
        assert_eq!(vm1.service_bundle_instance[0].service_bundle_manifest, "TireAnalytics");
        assert_eq!(vm1.service_bundle_instance[0].name, vec!["instance1"]);
        assert_eq!(vm1.service_bundle_instance[1].service_bundle_manifest, "TireAnalytics");
        assert_eq!(vm1.service_bundle_instance[1].name, vec!["instance2"]);
    }

    #[test]
    fn test_diagnostics_is_correctly_converted() {
        // GIVEN a VSIDL file with diagnostics
        let vsidl_content =
            std::fs::read_to_string("tests_vsidl_v1/vsidl/all_ast_node_types.vsidl").unwrap();

        // WHEN parsing the file
        let parsed_file = VsidlParser::parse(Rule::vsidl_file, &vsidl_content)
            .unwrap_or_else(|e| panic!("failed to parse vsidl file: {}", e));

        let vsidl_entry =
            converter::convert_to_vsidl_entry(parsed_file.into_iter().next().unwrap(), FILE_PATH)
                .unwrap();

        // THEN the diagnostics is correct
        assert_eq!(vsidl_entry.service_bundle.len(), 1);

        let service_bundle = &vsidl_entry.service_bundle[0];
        assert_eq!(service_bundle.name, "AllAstNodeTypes");
        assert!(service_bundle.diagnostics_declaration.clone().is_some());

        let diagnostics_declaration = &service_bundle.diagnostics_declaration.clone().unwrap();
        assert_eq!(diagnostics_declaration.data_item.len(), 1);

        let data_item = diagnostics_declaration.data_item[0].clone();
        assert_eq!(data_item.id, "data_item_id1");
        assert_eq!(data_item.message_name, "sdv.test.diagnostics.DataItemOne");
        assert!(data_item.is_writable);
        assert_eq!(diagnostics_declaration.io_control.len(), 1);

        let io_control = diagnostics_declaration.io_control[0].clone();
        assert_eq!(io_control.id, "io_control_data1");
        assert_eq!(io_control.message_name, "sdv.test.diagnostics.IoControllableData");
        assert_eq!(diagnostics_declaration.event.len(), 1);

        let event = diagnostics_declaration.event[0].clone();
        assert_eq!(event.id, "event1");
        assert_eq!(event.extended_data_message_name, "sdv.test.diagnostics.FirstEventExt");
        assert_eq!(event.fault_listener_mask, 0x3);
        assert_eq!(diagnostics_declaration.routine.len(), 1);

        let routine = diagnostics_declaration.routine[0].clone();
        assert_eq!(routine.id, "routine1");
        assert!(routine.start.is_some());

        let start = &routine.start.clone().unwrap();
        assert_eq!(start.request, "sdv.test.diagnostics.RoutineRequestParameter");
        assert_eq!(start.response, "sdv.test.diagnostics.RoutineResponseParameter");
        assert!(routine.stop.is_some());

        let stop = &routine.stop.clone().unwrap();
        assert_eq!(stop.response, "Temperature");
        assert!(routine.result.is_some());

        let result = &routine.result.clone().unwrap();
        assert_eq!(result.response, "Temperature");
    }

    #[test]
    fn test_some_ip_mapping_is_correctly_converted() {
        // GIVEN a VSIDL file with some_ip_mapping
        let vsidl_content =
            std::fs::read_to_string("tests_vsidl_v1/vsidl/all_ast_node_types.vsidl").unwrap();

        // WHEN parsing the file
        let parsed_file = VsidlParser::parse(Rule::vsidl_file, &vsidl_content)
            .unwrap_or_else(|e| panic!("failed to parse vsidl file: {}", e));

        let vsidl_entry =
            converter::convert_to_vsidl_entry(parsed_file.into_iter().next().unwrap(), FILE_PATH)
                .unwrap();

        // THEN the some_ip_mapping is correct
        assert_eq!(vsidl_entry.some_ip_mapping.len(), 6);

        let some_ip_mapping = &vsidl_entry.some_ip_mapping[0];
        let service_mapping = some_ip_mapping.mapping_type.as_ref().unwrap();
        match service_mapping {
            vsidl_v1::someip::some_ip_mapping::Mapping_type::SomeipServiceMapping(mapping) => {
                assert_eq!(mapping.someip_service_id, 0x3200);
                assert_eq!(mapping.version_major, 0x1);
                assert_eq!(mapping.version_minor, 0x0);

                assert_eq!(mapping.instance.len(), 1);
                assert_eq!(mapping.instance[0].instance_id, 0x1000);
                assert_eq!(
                    mapping.instance[0].sdv_service_unit_parameterization.get(&0),
                    Some(&"first_service_unit".to_string())
                );
                assert_eq!(
                    mapping.instance[0].sdv_service_unit_parameterization.get(&1),
                    Some(&"second_service_unit".to_string())
                );
                assert!(mapping.instance[0].sdv_topic_parameterization.contains_key(&0));
                assert_eq!(
                    mapping.instance[0].sdv_topic_parameterization.get(&0).unwrap().topic,
                    "first_topic"
                );
                assert_eq!(
                    mapping.instance[0].sdv_topic_parameterization.get(&0).unwrap().capacity,
                    10
                );
                assert!(mapping.instance[0].sdv_topic_parameterization.contains_key(&1));
                assert_eq!(
                    mapping.instance[0].sdv_topic_parameterization.get(&1).unwrap().topic,
                    "second_topic"
                );
                assert_eq!(
                    mapping.instance[0].sdv_topic_parameterization.get(&1).unwrap().capacity,
                    20
                );
                assert!(mapping.instance[0].sdv_topic_parameterization.contains_key(&2));
                assert_eq!(
                    mapping.instance[0].sdv_topic_parameterization.get(&2).unwrap().topic,
                    "third_topic"
                );
                assert_eq!(
                    mapping.instance[0].sdv_topic_parameterization.get(&2).unwrap().capacity,
                    30
                );
                assert!(mapping.instance[0].sdv_topic_parameterization.contains_key(&3));
                assert_eq!(
                    mapping.instance[0].sdv_topic_parameterization.get(&3).unwrap().topic,
                    "fourth_topic"
                );
                assert_eq!(
                    mapping.instance[0].sdv_topic_parameterization.get(&3).unwrap().capacity,
                    40
                );

                assert_eq!(mapping.instance_impl.len(), 4);

                // offered_event 1 (SimpleEvent)
                let instance_impl_0 = &mapping.instance_impl[0];
                if let Some(vsidl_v1::someip::some_ip_mapping::some_ip_instance_implementation::Interface_type::OfferedEvent(event)) = &instance_impl_0.interface_type {
                    if let Some(vsidl_v1::someip::some_ip_mapping::some_ip_instance_implementation::event::Event_type::SimpleEvent(simple_event)) = &event.event_type {
                        assert_eq!(simple_event.topic, 0);
                    } else {
                        panic!("Expected SimpleEvent");
                    }
                } else {
                    panic!("Expected OfferedEvent");
                }

                // offered_event 2 (SimpleEvent)
                let instance_impl_1 = &mapping.instance_impl[1];
                if let Some(vsidl_v1::someip::some_ip_mapping::some_ip_instance_implementation::Interface_type::OfferedEvent(event)) = &instance_impl_1.interface_type {
                    if let Some(vsidl_v1::someip::some_ip_mapping::some_ip_instance_implementation::event::Event_type::SimpleEvent(simple_event)) = &event.event_type {
                        assert_eq!(simple_event.topic, 1);
                    } else {
                        panic!("Expected SimpleEvent");
                    }
                } else {
                    panic!("Expected OfferedEvent");
                }

                // offered_event 3 (GroupEvent)
                let instance_impl_2 = &mapping.instance_impl[2];
                if let Some(vsidl_v1::someip::some_ip_mapping::some_ip_instance_implementation::Interface_type::OfferedEvent(event)) = &instance_impl_2.interface_type {
                    if let Some(vsidl_v1::someip::some_ip_mapping::some_ip_instance_implementation::event::Event_type::GroupEvent(group_event)) = &event.event_type {
                        assert_eq!(group_event.event_part.len(), 2);
                        assert_eq!(group_event.event_part[0].topic, 2);
                        assert_eq!(group_event.event_part[1].topic, 3);
                    } else {
                        panic!("Expected GroupEvent");
                    }
                } else {
                    panic!("Expected OfferedEvent");
                }

                let instance_impl = &mapping.instance_impl[3]; // The offered_interface is the 4th item
                let interface_type = instance_impl.interface_type.as_ref().unwrap();
                match interface_type {
                    vsidl_v1::someip::some_ip_mapping::some_ip_instance_implementation::Interface_type::OfferedInterface(rpc_interface) => {
                        assert_eq!(rpc_interface.sdv_unit_type.as_ref().unwrap().package_name, "com.android.sdv.someip");
                        assert_eq!(rpc_interface.sdv_unit_type.as_ref().unwrap().service_bundle_name, "SomeIpBroker");
                        assert_eq!(rpc_interface.sdv_unit_type.as_ref().unwrap().type_name, "SomeIpInterface");
                        assert_eq!(rpc_interface.service_unit, 1);
                        assert_eq!(rpc_interface.method.len(), 1);
                        assert_eq!(rpc_interface.method[0].procedure, "DoubleNum");
                        assert_eq!(rpc_interface.method[0].method_id, 0x1500);
                    },
                    _ => panic!("Expected OfferedInterface"),
                }
            }
            _ => panic!("Expected SomeipServiceMapping"),
        }
        let some_ip_mapping_2 = &vsidl_entry.some_ip_mapping[1];
        let service_mapping_2 = some_ip_mapping_2.mapping_type.as_ref().unwrap();
        match service_mapping_2 {
            vsidl_v1::someip::some_ip_mapping::Mapping_type::SdvTypeMapping(mapping) => {
                assert_eq!(
                    mapping.unit_type.as_ref().unwrap().package_name,
                    "com.android.sdv.someip.sample"
                );
                assert_eq!(
                    mapping.unit_type.as_ref().unwrap().service_bundle_name,
                    "ServiceBundleFoo"
                );
                assert_eq!(mapping.unit_type.as_ref().unwrap().type_name, "SdvInterface");
                assert_eq!(mapping.someip_service_id, 0x48);
                assert_eq!(mapping.version_major, 0x1);
                assert_eq!(mapping.version_minor, 0x0);
                assert_eq!(mapping.service_unit_mapping.len(), 1);
                assert_eq!(mapping.service_unit_mapping[0].instance_id, 0x0001);
            }
            _ => panic!("Expected SdvTypeMapping"),
        }
        let some_ip_mapping_3 = &vsidl_entry.some_ip_mapping[2];
        let service_mapping_3 = some_ip_mapping_3.mapping_type.as_ref().unwrap();
        match service_mapping_3 {
            vsidl_v1::someip::some_ip_mapping::Mapping_type::SdvTypeMapping(mapping) => {
                assert_eq!(
                    mapping.unit_type.as_ref().unwrap().package_name,
                    "com.android.sdv.someip.sample"
                );
                assert_eq!(
                    mapping.unit_type.as_ref().unwrap().service_bundle_name,
                    "ServiceBundleFoo"
                );
                assert_eq!(mapping.unit_type.as_ref().unwrap().type_name, "SdvInterface");
                assert_eq!(mapping.someip_service_id, 0x48);
                assert_eq!(mapping.version_major, 0x1);
                assert_eq!(mapping.version_minor, 0x0);
                match mapping.interface_type {
                    Some(vsidl_v1::someip::some_ip_mapping::sdv_type_mapping::Interface_type::OfferedTopic(ref offered_topic)) => {
                        match offered_topic.topic_mapping {
                            Some(vsidl_v1::someip::some_ip_mapping::sdv_type_mapping::topic::Topic_mapping::SomeipFfMethods(val)) => assert!(val),
                            _ => panic!("Expected SomeipFfMethods"),
                        }
                    }
                    Some(vsidl_v1::someip::some_ip_mapping::sdv_type_mapping::Interface_type::OfferedInterface(ref offered_interface)) => {
                        assert_eq!(offered_interface.method.len(), 1);
                        assert_eq!(offered_interface.method[0].procedure, "TestMethod");
                        assert_eq!(offered_interface.method[0].method_id, 0x0001);
                    }
                    _ => panic!("Expected OfferedTopic or OfferedInterface"),
                }
                assert_eq!(mapping.service_unit_mapping.len(), 1);
                assert_eq!(mapping.service_unit_mapping[0].instance_id, 0x0001);
                assert_eq!(mapping.service_unit_mapping[0].fire_and_forget_method.len(), 1);
                let ff_method = &mapping.service_unit_mapping[0].fire_and_forget_method[0];
                assert_eq!(ff_method.service_id, 0x3700);
                assert_eq!(ff_method.instance_id, 0x1000);
                assert_eq!(ff_method.version_major, 0x1);
                assert_eq!(ff_method.version_minor, 0x0);
                assert_eq!(ff_method.method_id, 0x1000);
            }
            _ => panic!("Expected SdvTypeMapping for mapping 3"),
        }
        let some_ip_mapping_4 = &vsidl_entry.some_ip_mapping[3];
        let service_mapping_4 = some_ip_mapping_4.mapping_type.as_ref().unwrap();
        match service_mapping_4 {
            vsidl_v1::someip::some_ip_mapping::Mapping_type::SdvTypeMapping(mapping) => {
                assert_eq!(
                    mapping.unit_type.as_ref().unwrap().package_name,
                    "com.android.sdv.test.someip.soa"
                );
                assert_eq!(mapping.unit_type.as_ref().unwrap().type_name, "TestRpc");
                assert_eq!(mapping.someip_service_id, 0x4002);
                assert_eq!(mapping.version_major, 0x1);
                assert_eq!(mapping.version_minor, 0x0);
                // Check service_oriented_mapping -> RpcInterfaceMapping
                let som = mapping.service_oriented_mapping.as_ref().unwrap();
                match som.soa_mapping_type.as_ref().unwrap() {
                    vsidl_v1::someip::some_ip_mapping::sdv_type_mapping::service_oriented_mapping::Soa_mapping_type::RpcInterfaceMapping(rpc_mapping) => {
                        assert_eq!(rpc_mapping.rpc_channel_mapping.len(), 2);
                        assert_eq!(rpc_mapping.rpc_channel_mapping[0].channel, "test_rpc_channel");
                        assert_eq!(rpc_mapping.rpc_channel_mapping[0].instance_id, 0x0001);
                        assert_eq!(rpc_mapping.rpc_channel_mapping[1].channel, "test_rpc_channel_2");
                        assert_eq!(rpc_mapping.rpc_channel_mapping[1].instance_id, 0x0002);
                        let offered_interface = rpc_mapping.offered_interface.as_ref().unwrap();
                        assert_eq!(offered_interface.method.len(), 1);
                        let method = &offered_interface.method[0];
                        assert_eq!(method.procedure, "TestMethod");
                        assert_eq!(method.method_id, 0x0001);
                        let req_mapping = method.request_payload_mapping.as_ref().unwrap();
                        assert_eq!(req_mapping.length_field_size, Some(vsidl_v1::someip_type::some_ip_type::LengthFieldSize::ZERO.into()));
                        assert_eq!(req_mapping.field.len(), 1);
                        assert_eq!(req_mapping.field[0].field_name, "req_val");
                        assert_eq!(req_mapping.field[0].field_type.as_ref().unwrap().someip_type.as_ref().unwrap(), &vsidl_v1::someip_type::some_ip_type::Someip_type::SomeipPrimitive(vsidl_v1::someip_type::some_ip_type::SomeIpPrimitive::INT16.into()));
                        let res_mapping = method.response_payload_mapping.as_ref().unwrap();
                        assert_eq!(res_mapping.length_field_size, Some(vsidl_v1::someip_type::some_ip_type::LengthFieldSize::ZERO.into()));
                        assert_eq!(res_mapping.field.len(), 1);
                        assert_eq!(res_mapping.field[0].field_name, "res_val");
                        assert_eq!(res_mapping.field[0].field_type.as_ref().unwrap().someip_type.as_ref().unwrap(), &vsidl_v1::someip_type::some_ip_type::Someip_type::SomeipPrimitive(vsidl_v1::someip_type::some_ip_type::SomeIpPrimitive::INT16.into()));
                    }
                    _ => panic!("Expected RpcInterfaceMapping"),
                }
            }
            _ => panic!("Expected SdvTypeMapping for mapping 4"),
        }
        let some_ip_mapping_5 = &vsidl_entry.some_ip_mapping[4];
        let service_mapping_5 = some_ip_mapping_5.mapping_type.as_ref().unwrap();
        match service_mapping_5 {
            vsidl_v1::someip::some_ip_mapping::Mapping_type::SdvTypeMapping(mapping) => {
                assert_eq!(
                    mapping.unit_type.as_ref().unwrap().package_name,
                    "com.android.sdv.someip.sample"
                );
                assert_eq!(mapping.unit_type.as_ref().unwrap().type_name, "SimpleMapping");
                assert_eq!(mapping.someip_service_id, 0x14);
                assert_eq!(mapping.version_major, 0x1);
                assert_eq!(mapping.version_minor, 0x0);
                let som = mapping.service_oriented_mapping.as_ref().unwrap();
                match som.soa_mapping_type.as_ref().unwrap() {
                    vsidl_v1::someip::some_ip_mapping::sdv_type_mapping::service_oriented_mapping::Soa_mapping_type::PublicationMapping(pub_mapping) => {
                        assert_eq!(pub_mapping.topic_mapping.len(), 2);
                        assert_eq!(pub_mapping.topic_mapping[0].topic, "soa-simple-mapping-topic");
                        assert_eq!(pub_mapping.topic_mapping[0].instance_id, 0x1);
                        assert_eq!(pub_mapping.topic_mapping[1].topic, "soa-simple-mapping-different-topic");
                        assert_eq!(pub_mapping.topic_mapping[1].instance_id, 0x2);
                        let offered_topic = pub_mapping.offered_topic.as_ref().unwrap();
                        let type_def = offered_topic.type_definition.as_ref().unwrap();
                        assert_eq!(type_def.length_field_size, Some(vsidl_v1::someip_type::some_ip_type::LengthFieldSize::ZERO.into()));
                        assert_eq!(type_def.field.len(), 1);
                        assert_eq!(type_def.field[0].field_name, "value");
                        assert_eq!(type_def.field[0].field_type.as_ref().unwrap().someip_type.as_ref().unwrap(), &vsidl_v1::someip_type::some_ip_type::Someip_type::SomeipPrimitive(vsidl_v1::someip_type::some_ip_type::SomeIpPrimitive::UINT32.into()));
                        match offered_topic.topic_mapping.as_ref().unwrap() {
                            vsidl_v1::someip::some_ip_mapping::sdv_type_mapping::topic::Topic_mapping::SimpleMapping(sm) => {
                                assert_eq!(sm.group_id, 0x491);
                                assert_eq!(sm.event_id, 54);
                            }
                            _ => panic!("Expected SimpleMapping"),
                        }
                    }
                    _ => panic!("Expected PublicationMapping"),
                }
            }
            _ => panic!("Expected SdvTypeMapping for mapping 5"),
        }
        let some_ip_mapping_6 = &vsidl_entry.some_ip_mapping[5];
        let service_mapping_6 = some_ip_mapping_6.mapping_type.as_ref().unwrap();
        match service_mapping_6 {
            vsidl_v1::someip::some_ip_mapping::Mapping_type::SdvTypeMapping(mapping) => {
                assert_eq!(
                    mapping.unit_type.as_ref().unwrap().package_name,
                    "com.android.sdv.sample.someip.test"
                );
                assert_eq!(mapping.unit_type.as_ref().unwrap().type_name, "TestMessage");
                assert_eq!(mapping.someip_service_id, 0x15);
                assert_eq!(mapping.version_major, 0x2);
                assert_eq!(mapping.version_minor, 0x1);
                let som = mapping.service_oriented_mapping.as_ref().unwrap();
                match som.soa_mapping_type.as_ref().unwrap() {
                    vsidl_v1::someip::some_ip_mapping::sdv_type_mapping::service_oriented_mapping::Soa_mapping_type::PublicationMapping(pub_mapping) => {
                        assert_eq!(pub_mapping.topic_mapping.len(), 1);
                        assert_eq!(pub_mapping.topic_mapping[0].topic, "soa-fire-and-forget-topic");
                        assert_eq!(pub_mapping.topic_mapping[0].instance_id, 0x4);
                        // Assertions for the new fire_and_forget_method
                        assert_eq!(pub_mapping.topic_mapping[0].fire_and_forget_method.len(), 1);
                        let ff_method = &pub_mapping.topic_mapping[0].fire_and_forget_method[0];
                        assert_eq!(ff_method.service_id, 0x3800);
                        assert_eq!(ff_method.instance_id, 0x1010);
                        assert_eq!(ff_method.version_major, 0x6);
                        assert_eq!(ff_method.version_minor, 0x7);
                        assert_eq!(ff_method.method_id, 0x1100);
                        let offered_topic = pub_mapping.offered_topic.as_ref().unwrap();
                        let type_def = offered_topic.type_definition.as_ref().unwrap();
                        assert_eq!(type_def.length_field_size, Some(vsidl_v1::someip_type::some_ip_type::LengthFieldSize::ZERO.into()));
                        assert_eq!(type_def.field.len(), 1);
                        assert_eq!(type_def.field[0].field_name, "test_int");
                        assert_eq!(type_def.field[0].field_type.as_ref().unwrap().someip_type.as_ref().unwrap(), &vsidl_v1::someip_type::some_ip_type::Someip_type::SomeipPrimitive(vsidl_v1::someip_type::some_ip_type::SomeIpPrimitive::UINT32.into()));
                        match offered_topic.topic_mapping.as_ref().unwrap() {
                            vsidl_v1::someip::some_ip_mapping::sdv_type_mapping::topic::Topic_mapping::SomeipFfMethods(val) => assert!(val),
                            _ => panic!("Expected SomeipFfMethods"),
                        }
                    }
                    _ => panic!("Expected PublicationMapping"),
                }
            }
            _ => panic!("Expected SdvTypeMapping for mapping 6"),
        }
    }

    #[test]
    fn test_some_ip_mapping_v2_is_correctly_converted() {
        // GIVEN a VSIDL file with a v2 SOME/IP mapping
        let vsidl_content =
            std::fs::read_to_string("tests_vsidl_v1/vsidl/all_ast_node_types.vsidl").unwrap();

        // WHEN parsing the file
        let parsed_file = VsidlParser::parse(Rule::vsidl_file, &vsidl_content)
            .unwrap_or_else(|e| panic!("failed to parse vsidl file: {}", e));

        let vsidl_entry =
            converter::convert_to_vsidl_entry(parsed_file.into_iter().next().unwrap(), FILE_PATH)
                .unwrap();

        // THEN the parsed SOME/IP mappings are correct
        assert_eq!(vsidl_entry.someip_to_sdv.len(), 1);

        let someip_to_sdv = &vsidl_entry.someip_to_sdv[0];
        assert_eq!(someip_to_sdv.service_id, 10);
        assert_eq!(someip_to_sdv.major_version, 1);
        assert_eq!(someip_to_sdv.minor_version, 2);
        assert_eq!(someip_to_sdv.instance_id, 3);

        assert_eq!(someip_to_sdv.event.len(), 1);

        let event = &someip_to_sdv.event[0];
        assert_eq!(event.source.group_id, 20);
        assert_eq!(event.source.event_id, 30);

        assert_eq!(event.publisher.message, "Pressure");
        assert_eq!(event.publisher.topic, "one");
        assert_eq!(event.publisher.capacity, 8);
        assert!(event.publisher.service_unit_name.is_some());
        assert_eq!(
            event.publisher.service_unit_name.as_ref().unwrap(),
            "pressure-service-unit-name"
        );

        assert_eq!(someip_to_sdv.server.len(), 1);

        let server = &someip_to_sdv.server[0];
        assert_eq!(server.service, "PlaceholderRpc");
        assert_eq!(server.channel, "my-server");
        assert_eq!(server.method.len(), 1);

        let method = &server.method[0];
        assert_eq!(method.id, 40);
        assert_eq!(method.name, "MyMethod");

        assert!(method.service_arg_mapping.is_some());
        assert_eq!(method.service_arg_mapping.as_ref().unwrap(), "sdv.test.MyMethodArg");

        assert!(method.service_return_mapping.is_some());
        assert_eq!(method.service_return_mapping.as_ref().unwrap(), "sdv.test.MyMethodReturn");

        let splittable_event = &someip_to_sdv.splittable_event[0];
        assert_eq!(splittable_event.source.group_id, 50);
        assert_eq!(splittable_event.source.event_id, 60);
        assert_eq!(splittable_event.event_message, "Pressure");
        assert_eq!(splittable_event.publisher.len(), 1);

        let publisher = &splittable_event.publisher[0];
        assert_eq!(publisher.message, "Pressure");
        assert_eq!(publisher.topic, "two");
        assert_eq!(publisher.capacity, 10);
        assert!(publisher.service_unit_name.is_some());
        assert_eq!(publisher.service_unit_name.as_ref().unwrap(), "pressure-service-unit-name-2");

        assert!(publisher.message_mapping.is_some());
        assert_eq!(publisher.message_mapping.as_ref().unwrap(), "sdv.test.PressureMapping2");

        assert_eq!(vsidl_entry.sdv_to_someip.len(), 1);
        let sdv_to_someip = &vsidl_entry.sdv_to_someip[0];

        assert_eq!(sdv_to_someip.subscriber.len(), 1);
        let subscriber = &sdv_to_someip.subscriber[0];
        assert_eq!(subscriber.message, "Pressure");
        assert_eq!(subscriber.topic, "one");
        assert!(subscriber.message_mapping.is_some());
        assert_eq!(subscriber.message_mapping.as_ref().unwrap(), "sdv.test.PressureMapping");

        assert!(subscriber.event.is_some());
        let event = subscriber.event.as_ref().unwrap();
        assert_eq!(event.service_id, 10);
        assert_eq!(event.major_version, 1);
        assert_eq!(event.minor_version, 2);
        assert_eq!(event.instance_id, 3);
        assert_eq!(event.group_id, 20);
        assert_eq!(event.event_id, 30);

        assert_eq!(subscriber.ff_trigger.len(), 1);
        let ff_trigger = &subscriber.ff_trigger[0];
        assert_eq!(ff_trigger.service_id, 10);
        assert_eq!(ff_trigger.major_version, 1);
        assert_eq!(ff_trigger.minor_version, 2);
        assert_eq!(ff_trigger.instance_id, 3);
        assert_eq!(ff_trigger.method_id, 40);

        assert_eq!(sdv_to_someip.client.len(), 1);
        let client = &sdv_to_someip.client[0];
        assert_eq!(client.service, "PlaceholderRpc");
        assert_eq!(client.channel, "my-server");
        assert_eq!(client.service_instance.service_id, 10);
        assert_eq!(client.service_instance.major_version, 1);
        assert_eq!(client.service_instance.minor_version, 2);
        assert_eq!(client.service_instance.instance_id, 3);

        assert_eq!(client.method.len(), 1);
        let method = &client.method[0];
        assert_eq!(method.id, 40);
        assert_eq!(method.name, "MyMethod");

        assert!(method.service_arg_mapping.is_some());
        assert_eq!(method.service_arg_mapping.as_ref().unwrap(), "sdv.test.MyMethodArg");

        assert!(method.service_return_mapping.is_some());
        assert_eq!(method.service_return_mapping.as_ref().unwrap(), "sdv.test.MyMethodReturn");
    }

    #[test]
    fn test_vhal_mapping_is_correctly_converted() {
        // GIVEN a VSIDL file with vhal_mapping
        let vsidl_content =
            std::fs::read_to_string("tests_vsidl_v1/vsidl/all_ast_node_types.vsidl").unwrap();

        // WHEN parsing the file
        let parsed_file = VsidlParser::parse(Rule::vsidl_file, &vsidl_content)
            .unwrap_or_else(|e| panic!("failed to parse vsidl file: {}", e));

        let vsidl_entry =
            converter::convert_to_vsidl_entry(parsed_file.into_iter().next().unwrap(), FILE_PATH)
                .unwrap();

        // THEN the vhal_mapping is correct
        assert_eq!(vsidl_entry.vhal_mapping.len(), 1);

        let vhal_mapping = &vsidl_entry.vhal_mapping[0];
        // Property
        assert!(vhal_mapping.property.is_some());

        let property = vhal_mapping.property.as_ref().unwrap();
        assert!(property.prop_config.is_some());

        let prop_config = property.prop_config.as_ref().unwrap();
        assert_eq!(prop_config.prop, 392168201);
        // Source
        assert!(vhal_mapping.source.is_some());

        let source = vhal_mapping.source.as_ref().unwrap();
        assert_eq!(source.unit_type, "sdv.test.TirePressure");
        assert_eq!(source.field_path, "pressure");
        // Area mapping
        assert_eq!(vhal_mapping.area_mapping.len(), 4);

        let area_mapping = &vhal_mapping.area_mapping[0];
        assert_eq!(area_mapping.publication_instance, "FRONT_LEFT");
    }

    #[test]
    fn test_pest_vs_protobuf_parsing() {
        // GIVEN a VSIDL file with all AST node types
        let vsidl_content =
            std::fs::read_to_string("tests_vsidl_v1/vsidl/all_ast_node_types.vsidl").unwrap();

        // WHEN parsing using Protobuf (old way)
        let vsidl_entry_proto =
            protobuf::text_format::parse_from_str::<vsidl_v1::syntax::VsidlEntry>(&vsidl_content)
                .unwrap();

        // WHEN parsing using Pest (new way)
        let parsed_file = VsidlParser::parse(Rule::vsidl_file, &vsidl_content)
            .unwrap_or_else(|e| panic!("failed to parse vsidl file: {}", e));

        let mut vsidl_entry_pest = converter::convert_to_vsidl_entry(
            parsed_file.into_iter().next().unwrap(),
            "all_ast_node_types.vsidl",
        )
        .unwrap();

        // THEN they should be equal after clearing spans
        vsidl_entry_pest.accept(&mut SpanClearVisitor);
        assert_eq!(vsidl_entry_pest, vsidl_entry_proto);
    }

    #[test]
    fn test_extension_conversion() {
        let vsidl_content = r#"
package: "test.extension"

extension {
  [type.googleapis.com/sdv.vsidl.v1.Span] {
    start: 1
    end: 10
  }
  [type.googleapis.com/sdv.vsidl.v1.Span] {
    start: 2
    end: 20
  }
}

extension {
  type_url: "type.googleapis.com/sdv.vsidl.v1.Span"
  value: "base64value"
}

service_bundle {
  name: "MyBundle"
  extension {
    [sdv.vsidl.v1.Span] {
      start: 20
      end: 30
    }
  }
}
"#;
        let parsed_file = VsidlParser::parse(Rule::vsidl_file, vsidl_content)
            .unwrap_or_else(|e| panic!("failed to parse vsidl file: {}", e));

        let vsidl_entry =
            converter::convert_to_vsidl_entry(parsed_file.into_iter().next().unwrap(), FILE_PATH)
                .unwrap();

        // 2 from grouped first block, 1 from regular field second block
        assert_eq!(vsidl_entry.extension.len(), 3);
        assert_eq!(vsidl_entry.extension[0].type_url, "deprecated");
        assert_eq!(vsidl_entry.extension[1].type_url, "deprecated");
        assert_eq!(vsidl_entry.extension[2].type_url, "deprecated");
        assert_eq!(vsidl_entry.extension[0].value, b"deprecated");

        assert_eq!(vsidl_entry.service_bundle.len(), 1);
        let bundle = &vsidl_entry.service_bundle[0];
        assert_eq!(bundle.extension.len(), 1);
        assert_eq!(bundle.extension[0].type_url, "deprecated");
    }

    #[test]
    fn test_negative_number_returns_error() {
        let vsidl_content = r#"
package: "reproduce.panic"
host {
  name: "host1"
  vm {
    name: "vm1"
    service_bundle_instance {
      service_bundle_manifest: "bundle1"
      health {
        initial_delay_ms: -20
      }
    }
  }
}
"#;
        let parsed_file = VsidlParser::parse(Rule::vsidl_file, vsidl_content).unwrap();

        let result = converter::convert_to_vsidl_entry(
            parsed_file.into_iter().next().unwrap(),
            "repro.vsidl",
        );
        assert!(result.is_err());
    }
}
