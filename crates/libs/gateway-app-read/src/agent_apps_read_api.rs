use super::GatewayAppReadClient;
use serde::de::DeserializeOwned;

pub use gateway_http::AgentAppsReadError;

impl GatewayAppReadClient {
    pub async fn agent_apps_read_request<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
        token: Option<&str>,
    ) -> Result<T, AgentAppsReadError> {
        #[cfg(target_arch = "wasm32")]
        if token.is_some() {
            return Err(AgentAppsReadError::Transport(
                "authorized application reads require native transport".into(),
            ));
        }
        #[cfg(not(target_arch = "wasm32"))]
        let transport = &self.transport.dynamic_host_client();
        #[cfg(target_arch = "wasm32")]
        let transport = &self.transport.client();
        let mut request = transport.get(format!("{}{path}", self.transport.endpoint().base_url())).query(query);
        if let Some(token) = token.filter(|token| !token.is_empty()) {
            let mut token = reqwest::header::HeaderValue::from_str(token)
                .map_err(|error| AgentAppsReadError::Transport(error.to_string()))?;
            token.set_sensitive(true);
            request = request.header("x-agent-apps-token", token);
        }
        let response = gateway_http::apply_request_context(request, self.transport.endpoint())
            .send()
            .await
            .map_err(|err| AgentAppsReadError::Transport(err.to_string()))?;
        let status = response.status();
        let bytes =
            response.bytes().await.map_err(|err| AgentAppsReadError::Transport(err.to_string()))?;
        if !status.is_success() {
            let body = serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                serde_json::Value::String(String::from_utf8_lossy(&bytes).into_owned())
            });
            return Err(AgentAppsReadError::Http { status: status.as_u16(), body });
        }
        serde_json::from_slice(&bytes).map_err(|err| AgentAppsReadError::Decode(err.to_string()))
    }
}
