use super::GatewayClient;
use vw_api_mcp_inspect::McpInspectResponse;

impl GatewayClient {
    pub async fn mcp_app_call(
        &self,
        session: &str,
        server: &str,
        binding: &str,
        name: &str,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        gateway_mcp::GatewayMcpClient::new(self.transport.clone())
            .mcp_app_call(session, server, binding, name, arguments).await
    }

    pub async fn mcp_inspect(&self) -> Result<McpInspectResponse, String> {
        gateway_mcp::GatewayMcpClient::new(self.transport.clone()).mcp_inspect().await
    }
}
