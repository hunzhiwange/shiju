use super::GatewayInteractionClient;
use vw_api_tools::{ListToolSpecsResponse, SessionMcpTool, SessionMcpToolsQuery};

impl GatewayInteractionClient {
    /// 获取网关当前暴露的工具名称列表。
    pub async fn tools_list(&self) -> Result<Vec<String>, String> {
        let response: ListToolSpecsResponse = self.transport.get_json("/v1/tools", &[]).await?;
        Ok(response.items.into_iter().map(|item| item.id.0).collect())
    }

    pub async fn session_mcp_tools(
        &self,
        scope: &SessionMcpToolsQuery,
    ) -> Result<Vec<SessionMcpTool>, String> {
        let mut query = gateway_http::directory_query(scope.directory.as_deref());
        query.push(("agent".into(), scope.agent.clone()));
        if let Some(session_id) = &scope.session_id {
            query.push(("session_id".into(), session_id.clone()));
        }
        self.transport.get_json("/v1/session/mcp-tools", &query).await
    }
}

#[cfg(test)]
#[path = "tools_api_tests.rs"]
mod tools_api_tests;
