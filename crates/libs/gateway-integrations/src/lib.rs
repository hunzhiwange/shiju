#![cfg(not(target_arch = "wasm32"))]
pub mod handlers;

use agent_config::runtime::Config;
use axum::{Json, http::{HeaderMap, StatusCode}};
use std::collections::BTreeMap;

pub trait IntegrationsHost: Send + Sync + 'static {
    type State: Clone + Send + Sync + 'static;
    type Settings: serde::Serialize;
    fn config(state: &Self::State) -> &parking_lot::Mutex<Config>;
    fn require_auth(state: &Self::State, headers: &HeaderMap)
        -> Result<(), (StatusCode, Json<serde_json::Value>)>;
    fn build_integration_settings_payload(config: &Config) -> Self::Settings;
    fn config_revision(config: &Config) -> String;
    fn apply_integration_credentials_update(config: &Config, id: &str,
        fields: &BTreeMap<String, String>) -> Result<Config, String>;
}

#[derive(serde::Deserialize)]
pub struct IntegrationCredentialsUpdateBody {
    pub revision: Option<String>,

    #[serde(default)]
    pub fields: BTreeMap<String, String>,
}
