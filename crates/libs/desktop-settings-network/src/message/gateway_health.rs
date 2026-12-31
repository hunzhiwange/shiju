use std::sync::OnceLock;

use crate::server_health_key;
use crate::state::GatewayClientServerDraft;

#[cfg(not(target_arch = "wasm32"))]
fn health_client(is_loopback: bool) -> Result<reqwest::Client, String> {
    static DEFAULT_HEALTH_CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    static LOOPBACK_HEALTH_CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    let slot = if is_loopback { &LOOPBACK_HEALTH_CLIENT } else { &DEFAULT_HEALTH_CLIENT };
    slot.get_or_init(|| {
        let builder = reqwest::Client::builder().timeout(std::time::Duration::from_secs(4));
        let builder = if is_loopback { builder.no_proxy() } else { builder };
        builder.build().map_err(|err| err.to_string())
    })
    .clone()
}

#[cfg(target_arch = "wasm32")]
fn health_client(_is_loopback: bool) -> Result<reqwest::Client, String> {
    static WASM_HEALTH_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    Ok(WASM_HEALTH_CLIENT.get_or_init(reqwest::Client::new).clone())
}

async fn check_server(url: &str, port: u16) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    let is_loopback = {
        let host = reqwest::Url::parse(url)
            .ok()
            .and_then(|parsed| parsed.host_str().map(str::to_owned))
            .unwrap_or_default();
        gateway_endpoint::GatewayEndpoint::new(host, port).is_loopback()
    };
    #[cfg(target_arch = "wasm32")]
    let is_loopback = {
        let _ = port;
        false
    };

    let Ok(client) = health_client(is_loopback) else {
        return false;
    };
    match client.get(url).send().await {
        Ok(response) => response.status() == reqwest::StatusCode::OK,
        Err(error) => {
            tracing::debug!(target: "vw_desktop", url = %url, error = ?error, "gateway health request failed");
            false
        }
    }
}

pub async fn check_servers(servers: Vec<GatewayClientServerDraft>) -> Vec<(String, bool)> {
    let probes = servers.into_iter().filter_map(|server| {
        let key = server_health_key(&server)?;
        let port = server.port;
        Some(async move {
            let healthy = check_server(&key, port).await;
            (key, healthy)
        })
    });
    iced::futures::future::join_all(probes).await
}
