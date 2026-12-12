use super::GatewayMcpClient;
use vw_api_mcp_inspect::McpInspectResponse;

impl GatewayMcpClient {
    pub async fn mcp_app_call(
        &self,
        session: &str,
        server: &str,
        binding: &str,
        name: &str,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        self.transport.post_json("/v1/mcp/apps/call", &[], &serde_json::json!({"session":session,"server":server,"binding":binding,"name":name,"arguments":arguments})).await
    }

    pub async fn mcp_inspect(&self) -> Result<McpInspectResponse, String> {
        self.mcp_inspect_in(None, None).await
    }

    pub async fn mcp_inspect_in(
        &self,
        directory: Option<&str>,
        server: Option<&str>,
    ) -> Result<McpInspectResponse, String> {
        let mut query = gateway_http::directory_query(directory);
        if let Some(name) = server {
            query.push(("server".into(), name.into()));
        }
        self.transport.get_json("/v1/mcp/inspect", &query).await
    }
}
