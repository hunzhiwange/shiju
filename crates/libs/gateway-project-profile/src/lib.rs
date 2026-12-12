pub mod project_profile_api;
pub use project_profile_api::{
    ProjectProfileApiError, ProjectProfileApiScope, ProjectProfileCurrent,
    ProjectProfileDeleted, ProjectProfileStoredResult,
};

#[derive(Debug, Clone)]
pub struct GatewayProjectProfileClient {
    transport: gateway_http::GatewayTransport,
}

impl GatewayProjectProfileClient {
    pub fn new(transport: gateway_http::GatewayTransport) -> Self {
        Self { transport }
    }
}
