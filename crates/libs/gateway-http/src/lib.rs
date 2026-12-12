use gateway_endpoint::GatewayEndpoint;

mod http;
mod request_helpers;
#[cfg(any(unix, windows))]
pub mod local_media;
pub use http::*;
#[cfg(not(target_arch = "wasm32"))]
pub use request_helpers::get_json_blocking;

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
        let builder = || {
            let builder = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(REQUEST_TIMEOUT_SECS));
            if endpoint.is_loopback() { builder.no_proxy() } else { builder }
        };
        #[cfg(target_arch = "wasm32")]
        let builder = reqwest::Client::builder;
        #[cfg(not(target_arch = "wasm32"))]
        let dynamic_host_client = builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map_err(|err| err.to_string())?;
        let client = builder().build().map_err(|err| err.to_string())?;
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
        let builder = reqwest::Client::builder();
        #[cfg(not(target_arch = "wasm32"))]
        let builder = if self.endpoint.is_loopback() { builder.no_proxy() } else { builder };
        builder.build().map_err(|err| err.to_string())
    }

    pub fn client(&self) -> &reqwest::Client {
        &self.client
    }
}

#[cfg(test)]
mod test_support;

mod agent_apps_error;
pub use agent_apps_error::AgentAppsReadError;
