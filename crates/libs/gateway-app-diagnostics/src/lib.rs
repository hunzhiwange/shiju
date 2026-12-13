#[derive(Debug, Clone)]
pub struct GatewayAppDiagnosticsClient {
    transport: gateway_http::GatewayTransport,
}

impl GatewayAppDiagnosticsClient {
    pub fn new(transport: gateway_http::GatewayTransport) -> Self {
        Self { transport }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum AgentAppsSettingsError {
    Transport(String),
    Http { status: u16, body: serde_json::Value },
    Decode(String),
}
impl std::fmt::Display for AgentAppsSettingsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(message) | Self::Decode(message) => f.write_str(message),
            Self::Http { status, body } => {
                write!(f, "application diagnostics HTTP {status}: {body}")
            }
        }
    }
}
impl std::error::Error for AgentAppsSettingsError {}

mod agent_apps_diagnostics_api;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod agent_apps_diagnostics_api_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod test_support;
