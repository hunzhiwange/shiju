use serde_json::Value;

use super::GatewaySystemClient;
use gateway_http::{
    apply_request_context, directory_query, log_request, log_request_succeeded, response_error,
    transport_error,
};

impl GatewaySystemClient {
    pub async fn system_health(&self) -> Result<Value, String> {
        self.system_json("/v1/health", None).await
    }

    pub async fn system_metrics(&self) -> Result<String, String> {
        const PATH: &str = "/v1/metrics";

        log_request::<()>("GET", self.transport.endpoint(), PATH, &[], None);
        let request = self.transport.client().get(format!("{}{}", self.transport.endpoint().base_url(), PATH));
        let response = apply_request_context(request, self.transport.endpoint())
            .send()
            .await
            .map_err(|error| transport_error("GET", self.transport.endpoint(), PATH, error))?;
        if !response.status().is_success() {
            return Err(response_error("GET", self.transport.endpoint(), PATH, response).await);
        }
        log_request_succeeded("GET", self.transport.endpoint(), PATH);
        response.text().await.map_err(|error| error.to_string())
    }

    pub async fn system_status(&self) -> Result<Value, String> {
        self.system_json("/v1/status", None).await
    }

    pub async fn system_tools(&self) -> Result<Value, String> {
        self.system_json("/v1/tools", None).await
    }

    pub async fn system_mcp_inspect(&self) -> Result<Value, String> {
        self.system_json("/v1/mcp/inspect", None).await
    }

    pub async fn system_api_health(&self) -> Result<Value, String> {
        self.system_json("/v1/api-health", None).await
    }

    pub async fn system_global_health(&self) -> Result<Value, String> {
        self.system_json("/v1/global/health", None).await
    }

    pub async fn system_models(&self) -> Result<Value, String> {
        self.system_json("/v1/models", None).await
    }

    pub async fn system_path(&self, directory: Option<&str>) -> Result<Value, String> {
        self.system_json("/v1/path", directory).await
    }

    pub async fn system_vcs(&self, directory: Option<&str>) -> Result<Value, String> {
        self.system_json("/v1/vcs", directory).await
    }

    pub async fn system_commands(&self, directory: Option<&str>) -> Result<Value, String> {
        self.system_json("/v1/command", directory).await
    }

    pub async fn system_agents(&self, directory: Option<&str>) -> Result<Value, String> {
        self.system_json("/v1/agent", directory).await
    }

    pub async fn system_skills(&self, directory: Option<&str>) -> Result<Value, String> {
        self.system_json("/v1/skill", directory).await
    }

    pub async fn system_cli_tools(&self) -> Result<Value, String> {
        self.system_json("/v1/cli-tools", None).await
    }

    async fn system_json(&self, path: &str, directory: Option<&str>) -> Result<Value, String> {
        self.transport.get_json(path, &directory_query(directory)).await
    }
}
