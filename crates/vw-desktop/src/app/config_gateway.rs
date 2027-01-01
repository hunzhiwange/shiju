use crate::app::{Message, message::SettingsMessage};
use iced::Task;
use {gateway_endpoint::{GatewayEndpoint}, {vw_gateway_client::GatewayClient}};

use super::system_settings::load_gateway_client_bootstrap_config;


#[cfg(not(target_arch = "wasm32"))]
pub(super) use desktop_config::config_gateway::project_config_override_path;




pub use desktop_config::config_gateway::server_config_unreachable_error;

#[cfg(target_arch = "wasm32")]
pub fn spawn_gateway_task(
    tag: &'static str,
    future: impl std::future::Future<Output = Result<(), String>> + 'static,
) -> Task<Message> {
    Task::perform(async move { future.await }, move |result| {
        Message::Settings(Box::new(SettingsMessage::AgentConfigSaved { tag, result }))
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn spawn_gateway_task(
    tag: &'static str,
    future: impl std::future::Future<Output = Result<(), String>> + Send + 'static,
) -> Task<Message> {
    Task::perform(future, move |result| {
        Message::Settings(Box::new(SettingsMessage::AgentConfigSaved { tag, result }))
    })
}

pub fn gateway_client_endpoint() -> GatewayEndpoint {
    gateway_client_endpoint_from_config(&load_gateway_client_bootstrap_config())
}

pub(crate) fn is_native_loopback_gateway(endpoint: &GatewayEndpoint) -> bool {
    cfg!(not(target_arch = "wasm32")) && endpoint.is_loopback()
}

pub(super) use desktop_config::config_gateway::gateway_client_endpoint_from_config;

pub fn gateway_client() -> Result<GatewayClient, String> {
    GatewayClient::new(gateway_client_endpoint())
}

pub fn load_tools_list_via_gateway() -> Vec<String> {
    config_access().load_tools_list_via_gateway()
}


#[cfg(test)]
#[path = "config_gateway_tests.rs"]
mod config_gateway_tests;

fn config_access() -> desktop_config::ConfigAccess {
    desktop_config::ConfigAccess::new(gateway_client_endpoint(), None)
}

#[cfg(test)]
pub(super) use desktop_config::access::run_gateway_call;
