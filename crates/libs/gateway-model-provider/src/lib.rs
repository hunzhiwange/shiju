mod provider_api;
pub use model_types::{
    ProviderConnectRequest, ProviderConnectResult, ProviderConnectionChallenge,
    ProviderConnectionFlow, ProviderConnectionKind, ProviderConnectionMethod,
    ProviderConnectionSummary,
};
pub use provider_api::ProviderListResponse;

#[derive(Debug, Clone)]
pub struct GatewayModelProviderClient {
    transport: gateway_http::GatewayTransport,
}

impl GatewayModelProviderClient {
    pub fn new(transport: gateway_http::GatewayTransport) -> Self {
        Self { transport }
    }
}

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod model_connections_client_tests;
