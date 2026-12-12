use tool_context::ToolCallError;
use tool_types::ToolCallResult as AgentToolCallResult;
use vw_api_tools::ToolSpecDto;

pub trait McpToolRuntime: Send + Sync + 'static {
    fn spec_dtos(&self) -> Vec<ToolSpecDto>;
    fn execute_tool_call(&self, name: &str, input: &str)
        -> Result<AgentToolCallResult, ToolCallError>;
}
use rmcp::ErrorData as McpError;
use rmcp::ServiceExt;
use rmcp::handler::server::ServerHandler;
use rmcp::model::{
    CallToolRequestParam, CallToolResult, Content, Implementation, ListToolsResult,
    PaginatedRequestParam, ServerInfo, Tool,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::transport::io::stdio;
use serde_json::{Map, Value};
use std::sync::Arc;

#[derive(Clone)]
pub struct AgentToolServer {
    ctx: Arc<dyn McpToolRuntime>,
}

impl AgentToolServer {
    pub fn new(ctx: impl McpToolRuntime) -> Self {
        Self { ctx: Arc::new(ctx) }
    }

    pub async fn serve_stdio(self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let transport = stdio();

        let server = match self.serve(transport).await {
            Ok(server) => server,
            Err(e) => {
                let msg = e.to_string().to_lowercase();
                if msg.contains("connectionclosed") || msg.contains("connection closed") {
                    return Ok(());
                }
                return Err(e.into());
            }
        };

        match server.waiting().await {
            Ok(_) => {}
            Err(e) => {
                let msg = e.to_string().to_lowercase();
                if msg.contains("connectionclosed") || msg.contains("connection closed") {
                    return Ok(());
                }
                return Err(e.into());
            }
        }
        Ok(())
    }
}

fn mcp_tools_from_registry(ctx: &dyn McpToolRuntime) -> Vec<Tool> {
    ctx.spec_dtos()
        .into_iter()
        .map(|s| {
            let schema = match s.input_schema {
                Value::Object(m) => m,
                _ => Map::new(),
            };
            Tool::new(s.id.0, s.description, Arc::new(schema))
        })
        .collect()
}

fn serialize_tool_arguments(arguments: Option<Map<String, Value>>) -> String {
    let args = arguments.unwrap_or_default();
    serde_json::to_string(&Value::Object(args)).unwrap_or_else(|_| "{}".to_string())
}

fn call_tool_with_context(
    name: &str,
    arguments: Option<Map<String, Value>>,
    ctx: &dyn McpToolRuntime,
) -> CallToolResult {
    let input = serialize_tool_arguments(arguments);
    mcp_call_tool_result(ctx.execute_tool_call(name, &input))
}

fn mcp_call_tool_result(
    result: Result<AgentToolCallResult, ToolCallError>,
) -> CallToolResult {
    match result {
        Ok(r) => CallToolResult::success(vec![Content::text(r.model_text())]),
        Err(e) => CallToolResult::error(vec![Content::text(format!("{:?}", e))]),
    }
}

impl ServerHandler for AgentToolServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo {
            server_info: Implementation {
                name: "vibe-window".to_string(),
                title: None,
                version: product_version::VERSION.to_string(),
                icons: None,
                website_url: None,
            },
            instructions: Some("Expose vibe-window agent tools over MCP.".to_string()),
            ..Default::default()
        }
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParam>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult { tools: mcp_tools_from_registry(self.ctx.as_ref()), ..Default::default() })
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParam,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        let name = request.name;
        let arguments = request.arguments;
        Ok(call_tool_with_context(name.as_ref(), arguments, self.ctx.as_ref()))
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
