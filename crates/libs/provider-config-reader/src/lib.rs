#[cfg(target_arch = "wasm32")]
use once_cell::sync::Lazy;
use std::path::PathBuf;
#[cfg(target_arch = "wasm32")]
use std::sync::Mutex;
use config_aggregate::Config;
#[cfg(target_arch = "wasm32")]
use {gateway_endpoint::{GatewayEndpoint}, vw_gateway_client::{GatewayClient}};

const CONFIG_OVERRIDE_FILENAME: &str = ".vibewindow.json";

#[cfg(target_arch = "wasm32")]
static WASM_GATEWAY_ENDPOINT: Lazy<Mutex<Option<GatewayEndpoint>>> = Lazy::new(|| Mutex::new(None));

fn project_root() -> Option<PathBuf> {
    std::env::var_os("VIBEWINDOW_WORKSPACE")
        .filter(|value| !value.to_string_lossy().trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
}

pub fn project_config_override_path() -> Option<PathBuf> {
    project_root().map(|root| root.join(CONFIG_OVERRIDE_FILENAME))
}

pub fn config_path() -> Option<PathBuf> {
    project_config_override_path()
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn get() -> Config {
    let Some(path) = project_config_override_path() else {
        return Config::default();
    };
    let Ok(contents) = tokio::fs::read_to_string(&path).await else {
        return Config::default();
    };
    if contents.trim().is_empty() {
        return Config::default();
    }
    match serde_json::from_str::<Config>(&contents) {
        Ok(config) => config,
        Err(err) => {
            tracing::warn!(path = %path.display(), error = %err, "Failed to parse config file, using defaults");
            Config::default()
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub async fn get() -> Config {
    let Ok(client) = gateway_client() else {
        return Config::default();
    };
    let Ok(value) = gateway_config::GatewayConfigClient::new(client.transport().clone()).config_get(None).await else {
        return Config::default();
    };
    serde_json::from_value(value).unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
pub fn set_wasm_gateway_endpoint(endpoint: GatewayEndpoint) {
    if let Ok(mut slot) = WASM_GATEWAY_ENDPOINT.lock() {
        *slot = Some(endpoint);
    }
}

#[cfg(target_arch = "wasm32")]
pub fn gateway_client() -> Result<GatewayClient, String> {
    GatewayClient::new(current_wasm_gateway_endpoint())
}

#[cfg(target_arch = "wasm32")]
fn current_wasm_gateway_endpoint() -> GatewayEndpoint {
    if let Ok(slot) = WASM_GATEWAY_ENDPOINT.lock()
        && let Some(endpoint) = slot.clone()
    {
        return endpoint;
    }

    browser_location_gateway_endpoint()
}

#[cfg(target_arch = "wasm32")]
fn browser_location_gateway_endpoint() -> GatewayEndpoint {
    let Some(window) = web_sys::window() else {
        return GatewayEndpoint::new("127.0.0.1", config_gateway::DEFAULT_GATEWAY_PORT);
    };
    let location = window.location();
    let host = location.hostname().ok().filter(|value| !value.trim().is_empty());
    let protocol = location.protocol().ok().unwrap_or_default();
    let port = location
        .port()
        .ok()
        .and_then(|value| {
            let trimmed = value.trim();
            (!trimmed.is_empty()).then_some(trimmed.to_string())
        })
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(if protocol == "https:" { 443 } else { 80 });

    GatewayEndpoint::new(host.unwrap_or_else(|| "127.0.0.1".to_string()), port)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_blocking() -> Config {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => tokio::task::block_in_place(|| handle.block_on(get())),
        Err(_) => match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => runtime.block_on(get()),
            Err(_) => Config::default(),
        },
    }
}

#[cfg(target_arch = "wasm32")]
pub fn get_blocking() -> Config {
    Config::default()
}

pub async fn load_provider_overrides() -> Vec<(String, serde_json::Value)> {
    get()
        .await
        .providers
        .into_iter()
        .filter_map(|(provider_id, provider_cfg)| {
            provider_cfg
                .as_object()
                .map(|obj| (provider_id, serde_json::Value::Object(obj.clone())))
        })
        .collect()
}

pub async fn read_default_model() -> Option<String> {
    get().await.default_model
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod config_tests;
