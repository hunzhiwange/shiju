//! A gateway-owned MCP endpoint for the current ACP workflow turn.
use std::{
    net::Ipv4Addr,
    sync::{Arc, Mutex},
};

use acp_client::WORKFLOW_MCP_SERVER_NAME;
use agent_client_protocol::{HttpHeader, McpServerHttp};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use ring::hmac;
use serde_json::{Value, json};
use tokio_util::sync::{CancellationToken, DropGuard};
use tool_services::workflow_step::MoveWorkflowStepTool;
use vw_api_chat::chat::SCHEDULER_EXECUTION_SESSION_PREFIX;

use super::{Error, ParsedAcpOptions};
use crate::tools::{Tool, ToolUseContext, context::AgentContextHost};

pub(super) async fn mount(
    session: &str,
    options: &Value,
    parsed: &mut ParsedAcpOptions,
) -> Result<Option<DropGuard>, Error> {
    if !parsed.full_access
        || parsed.permission_mode == Some(acp_types::PermissionMode::DenyAll)
        || options["disable_tools"].as_bool() == Some(true)
        || !session.starts_with(SCHEDULER_EXECUTION_SESSION_PREFIX)
    {
        return Ok(None);
    }
    let tool = MoveWorkflowStepTool::<AgentContextHost>::new();
    let tenant = crate::session::ui_store::current_tenant_scope();
    let Some(context) = crate::tools::current_tool_use_context().filter(|context| {
        context.session() == session
            && context.tenant_scope() == tenant
            && !context.is_task_reply()
            && context
                .run_worktree_owner()
                .is_some_and(|owner| owner.can_mount_workflow_mcp(session))
            && context.delegated_tool_is_allowed(tool.name())
            && context.native_permission_action(tool.name(), &[], "*")
                != permission_types::Action::Deny
    }) else {
        return Ok(None);
    };
    if parsed
        .mcp_servers
        .iter()
        .any(|server| mcp_client::server_name(server) == WORKFLOW_MCP_SERVER_NAME)
    {
        return Err(setup_error("shiju-workflow is reserved for the scheduler's MCP server"));
    }

    let (server, lease) =
        start(context).await.map_err(|_| setup_error("Failed to start workflow MCP server"))?;
    parsed.workflow_mcp = Some(server);
    Ok(Some(lease))
}

fn setup_error(message: &str) -> Error {
    Error::Api(crate::session::message::AssistantError::Unknown { message: message.into() })
}

struct WorkflowMcp {
    context: Arc<ToolUseContext>,
    cancellation: CancellationToken,
    token_key: hmac::Key,
    token_tag: hmac::Tag,
    moved: Mutex<bool>,
}

async fn start(context: Arc<ToolUseContext>) -> anyhow::Result<(McpServerHttp, DropGuard)> {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let endpoint = format!("http://{}/mcp", listener.local_addr()?);
    let mut secret = [0; 32];
    getrandom::fill(&mut secret).map_err(|_| anyhow::anyhow!("MCP entropy unavailable"))?;
    let token = hex::encode(secret);
    let token_key = hmac::Key::new(hmac::HMAC_SHA256, &secret);
    let token_tag = hmac::sign(&token_key, token.as_bytes());
    let cancellation =
        context.abort_token().map(CancellationToken::child_token).unwrap_or_default();
    let app = Router::new()
        .route("/mcp", post(dispatch))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .with_state(Arc::new(WorkflowMcp {
            context,
            cancellation: cancellation.clone(),
            token_key,
            token_tag,
            moved: Mutex::new(false),
        }));
    let shutdown = cancellation.clone();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).with_graceful_shutdown(shutdown.cancelled_owned()).await;
    });
    let server = McpServerHttp::new(WORKFLOW_MCP_SERVER_NAME, endpoint)
        .headers(vec![HttpHeader::new("Authorization", format!("Bearer {token}"))]);
    Ok((server, cancellation.drop_guard()))
}

async fn dispatch(
    State(state): State<Arc<WorkflowMcp>>,
    headers: HeaderMap,
    Json(message): Json<Value>,
) -> Response {
    if headers.contains_key(header::ORIGIN) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));
    if state.cancellation.is_cancelled()
        || !token.is_some_and(|token| {
            hmac::verify(&state.token_key, token.as_bytes(), state.token_tag.as_ref()).is_ok()
        })
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if message["jsonrpc"] != "2.0" {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let method = message["method"].as_str().unwrap_or_default();
    if message.get("id").is_none()
        && matches!(method, "notifications/initialized" | "notifications/cancelled")
    {
        return StatusCode::ACCEPTED.into_response();
    }
    let Some(id) = message.get("id").filter(|id| id.is_string() || id.is_i64()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let tool = MoveWorkflowStepTool::<AgentContextHost>::new();
    let result = match method {
        "initialize" => json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {"tools": {}},
            "serverInfo": {"name": WORKFLOW_MCP_SERVER_NAME, "version": "1"},
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": [{
            "name": tool.name(),
            "description": tool.description(),
            "inputSchema": tool.parameters_schema(),
        }]}),
        "tools/call" if message["params"]["name"] == tool.name() => {
            let input = message["params"]["arguments"].clone();
            let outcome = tokio::task::spawn_blocking(move || state.move_step(input)).await;
            match outcome {
                Ok(Ok(data)) => json!({"content": [{"type": "text", "text": data.to_string()}]}),
                Ok(Err(error)) => {
                    let message = agent_util::credentials::scrub_credentials(&error.to_string());
                    json!({"isError": true, "content": [{"type": "text", "text": message}]})
                }
                Err(_) => json!({"isError": true, "content": [{
                    "type": "text", "text": "Workflow action failed"
                }]}),
            }
        }
        "tools/call" => return rpc_error(id, -32602, "Unknown workflow tool"),
        _ => return rpc_error(id, -32601, "Unknown MCP method"),
    };
    Json(json!({"jsonrpc": "2.0", "id": id, "result": result})).into_response()
}

#[cfg(test)]
#[path = "workflow_mcp_tests.rs"]
mod tests;

fn rpc_error(id: &Value, code: i32, message: &str) -> Response {
    Json(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}))
        .into_response()
}

impl WorkflowMcp {
    fn move_step(&self, input: Value) -> anyhow::Result<Value> {
        let mut moved = self.moved.lock().map_err(|_| anyhow::anyhow!("Workflow action failed"))?;
        anyhow::ensure!(!self.cancellation.is_cancelled(), "Workflow session ended");
        anyhow::ensure!(!*moved, "Workflow step already moved");
        let result =
            crate::session::ui_store::with_tenant_scope_sync(self.context.tenant_scope(), || {
                MoveWorkflowStepTool::<AgentContextHost>::new()
                    .call_in_context(&self.context, input)
            })?;
        *moved = true;
        Ok(result.data)
    }
}
