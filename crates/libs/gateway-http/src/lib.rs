use std::sync::OnceLock;

use gateway_endpoint::GatewayEndpoint;

mod http;
#[cfg(any(unix, windows))]
pub mod local_media;
mod request_helpers;
pub use http::*;
#[cfg(not(target_arch = "wasm32"))]
pub use request_helpers::get_json_blocking;

fn cached_client(
    slot: &'static OnceLock<Result<reqwest::Client, String>>,
    build: impl FnOnce() -> Result<reqwest::Client, reqwest::Error>,
) -> Result<reqwest::Client, String> {
    slot.get_or_init(|| build().map_err(|err| err.to_string())).clone()
}

#[cfg(not(target_arch = "wasm32"))]
fn pooled_standard_client(is_loopback: bool) -> Result<reqwest::Client, String> {
    static STANDARD_REMOTE: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    static STANDARD_LOOPBACK: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    let slot = if is_loopback { &STANDARD_LOOPBACK } else { &STANDARD_REMOTE };
    cached_client(slot, || {
        let builder = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(REQUEST_TIMEOUT_SECS));
        let builder = if is_loopback { builder.no_proxy() } else { builder };
        builder.build()
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn pooled_dynamic_host_client(is_loopback: bool) -> Result<reqwest::Client, String> {
    static DYNAMIC_HOST_REMOTE: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    static DYNAMIC_HOST_LOOPBACK: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    let slot = if is_loopback { &DYNAMIC_HOST_LOOPBACK } else { &DYNAMIC_HOST_REMOTE };
    cached_client(slot, || {
        let builder = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(REQUEST_TIMEOUT_SECS))
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never());
        let builder = if is_loopback { builder.no_proxy() } else { builder };
        builder.build()
    })
}

#[cfg(target_arch = "wasm32")]
fn pooled_wasm_client() -> Result<reqwest::Client, String> {
    static WASM_CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    cached_client(&WASM_CLIENT, || reqwest::Client::builder().build())
}

pub fn pooled_streaming_client(is_loopback: bool) -> Result<reqwest::Client, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static LONG_RUNNING_REMOTE: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
        static LONG_RUNNING_LOOPBACK: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
        let slot = if is_loopback { &LONG_RUNNING_LOOPBACK } else { &LONG_RUNNING_REMOTE };
        cached_client(slot, || {
            let builder = reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(REQUEST_TIMEOUT_SECS));
            let builder = if is_loopback { builder.no_proxy() } else { builder };
            builder.build()
        })
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = is_loopback;
        pooled_wasm_client()
    }
}

pub fn pooled_restricted_streaming_client(is_loopback: bool) -> Result<reqwest::Client, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static LONG_RUNNING_RESTRICTED_REMOTE: OnceLock<Result<reqwest::Client, String>> =
            OnceLock::new();
        static LONG_RUNNING_RESTRICTED_LOOPBACK: OnceLock<Result<reqwest::Client, String>> =
            OnceLock::new();
        let slot = if is_loopback {
            &LONG_RUNNING_RESTRICTED_LOOPBACK
        } else {
            &LONG_RUNNING_RESTRICTED_REMOTE
        };
        cached_client(slot, || {
            let builder = reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(REQUEST_TIMEOUT_SECS))
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never());
            let builder = if is_loopback { builder.no_proxy() } else { builder };
            builder.build()
        })
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = is_loopback;
        pooled_wasm_client()
    }
}

#[derive(Debug, Clone)]
pub struct GatewayTransport {
    endpoint: GatewayEndpoint,
    client: reqwest::Client,
    #[cfg(not(target_arch = "wasm32"))]
    dynamic_host_client: reqwest::Client,
}

impl GatewayTransport {
    pub fn new(endpoint: GatewayEndpoint) -> Result<Self, String> {
        #[cfg(not(target_arch = "wasm32"))]
        let is_loopback = endpoint.is_loopback();
        #[cfg(not(target_arch = "wasm32"))]
        let dynamic_host_client = pooled_dynamic_host_client(is_loopback)?;
        #[cfg(not(target_arch = "wasm32"))]
        let client = pooled_standard_client(is_loopback)?;
        #[cfg(target_arch = "wasm32")]
        let client = pooled_wasm_client()?;
        Ok(Self {
            endpoint,
            client,
            #[cfg(not(target_arch = "wasm32"))]
            dynamic_host_client,
        })
    }

    pub fn native_transport(&self) -> Result<&reqwest::Client, String> {
        #[cfg(target_arch = "wasm32")]
        {
            Err("authorized application requests require native transport".into())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Ok(&self.dynamic_host_client)
        }
    }

    pub fn endpoint(&self) -> &GatewayEndpoint {
        &self.endpoint
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn dynamic_host_client(&self) -> &reqwest::Client {
        &self.dynamic_host_client
    }

    pub fn long_running_client(&self) -> Result<reqwest::Client, String> {
        pooled_streaming_client(self.endpoint.is_loopback())
    }

    pub fn client(&self) -> &reqwest::Client {
        &self.client
    }
}

#[cfg(test)]
mod test_support;

mod agent_apps_error;
pub use agent_apps_error::AgentAppsReadError;
