pub mod utils;
pub mod models;
pub mod apps_usage_cards;
pub mod apps_usage_details;
pub mod apps_usage_script;
pub mod refresh;
use gateway_endpoint::GatewayEndpoint;
use vw_api_transport::id::TenantScope;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub gateway: String,
    pub tenant: TenantScope,
}

impl From<&GatewayEndpoint> for Identity {
    fn from(endpoint: &GatewayEndpoint) -> Self {
        Self { gateway: endpoint.base_url(), tenant: endpoint.tenant_scope().clone() }
    }
}
#[cfg(test)]
mod apps_usage_details_tests;

pub mod center;
pub mod apps_usage_settings;
pub mod components;
pub mod data;

pub mod view_types;
pub mod layout;
pub mod steps;
pub mod session_menu;
pub mod raw_modal;
pub mod styles;
#[cfg(test)]
mod view_test_fixture;

pub mod model_info;

pub mod panel;

#[cfg(test)]
mod desktop_split_30_tests;

#[cfg(test)]
mod desktop_split_19_tests;

pub mod card_update;
