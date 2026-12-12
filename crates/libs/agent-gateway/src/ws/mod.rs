pub fn initial_history<S, C, H>(
    state: &gateway_types::AppState<S, C, H>,
    protocol: impl FnOnce(&agent_config::runtime::Config, bool) -> Vec<ChatMessage>,
) -> anyhow::Result<Vec<ChatMessage>> {
    let timezone_name = state.config.lock().app_ui.system_settings.timezone.clone();
    let timezone = agent_util::locale::parse_timezone(&timezone_name)?;
    let config = state.config.lock();
    let system_prompt = channel_runtime::prompt::build_system_prompt(
        &config.workspace_dir, &state.model, &[], &[], timezone,
    );
    let skill_tool_enabled = state.tools_registry_exec.iter()
        .any(|tool| tool.name().eq_ignore_ascii_case("skill"));
    let mut history = protocol(&config, skill_tool_enabled);
    history.push(ChatMessage::system(&system_prompt));
    Ok(history)
}

pub type AppState<H> = gateway_types::AppState<<H as GatewayWsHost>::Sessions, <H as GatewayWsHost>::Channels, <H as GatewayWsHost>::Hooks>;
pub trait GatewayWsHost: Send + Sync + 'static {
    type Sessions: Clone + Send + Sync + 'static;
    type Channels: Clone + Send + Sync + 'static;
    type Hooks: Clone + Send + Sync + 'static;
    fn initial_history(state: &AppState<Self>) -> anyhow::Result<Vec<ChatMessage>> where Self: Sized;
    fn run_loop<'a>(state: &'a AppState<Self>, history: &'a mut Vec<ChatMessage>, provider: &'a str, approval: Option<Arc<ApprovalManager>>, security: Option<Arc<SecurityPolicy>>, delta: Option<tokio::sync::mpsc::Sender<String>>) -> impl std::future::Future<Output = anyhow::Result<String>> + Send + 'a where Self: Sized;
}
use agent_loop::progress::{
    DRAFT_CLEAR_SENTINEL, DRAFT_PROGRESS_SENTINEL, DRAFT_WS_EVENT_SENTINEL,
};
use agent_approval::ApprovalManager;
use model_types::ChatMessage;
use agent_security::policy::SecurityPolicy;
use axum::{
    extract::{
        State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, header},
    response::IntoResponse,
};
use serde_json::{Value, json};
use std::sync::Arc;
use vw_api_tools::ToolResultDto;

pub const EMPTY_WS_RESPONSE_FALLBACK: &str = "Tool execution completed, but the model returned no final text response. Please ask me to summarize the result.";

pub const WS_CHAT_SUBPROTOCOL: &str = "vibewindow.v1";

#[derive(Debug, Clone, PartialEq)]
pub enum WsDeltaEvent {
    ContentChunk(String),

    ToolCall {
        name: String,
        hint: Option<String>,
    },

    ToolResult {
        name: String,
        success: bool,
        duration_secs: Option<u64>,
        tool_call_id: Option<String>,
        result: Option<Box<ToolResultDto>>,
    },
}

pub fn parse_ws_private_event(progress: &str) -> Option<WsDeltaEvent> {
    let payload = progress.strip_prefix(DRAFT_WS_EVENT_SENTINEL)?.trim();
    let value = serde_json::from_str::<Value>(payload).ok()?;
    let event = value.get("event").and_then(Value::as_str)?;
    if event != "tool_result" {
        return None;
    }

    let result = value
        .get("result")
        .cloned()
        .and_then(|value| serde_json::from_value::<ToolResultDto>(value).ok());
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .or_else(|| {
            result
                .as_ref()
                .and_then(|dto| dto.tool_id.as_ref().map(|tool_id| tool_id.as_ref().to_string()))
        })
        .unwrap_or_else(|| "tool".to_string());
    let success = result
        .as_ref()
        .and_then(|dto| dto.success)
        .or_else(|| value.get("success").and_then(Value::as_bool))
        .unwrap_or(false);
    let duration_secs = value.get("duration_secs").and_then(Value::as_u64);
    let tool_call_id = result
        .as_ref()
        .and_then(|dto| dto.tool_use_id.clone())
        .or_else(|| value.get("tool_call_id").and_then(Value::as_str).map(ToOwned::to_owned));

    Some(WsDeltaEvent::ToolResult {
        name,
        success,
        duration_secs,
        tool_call_id,
        result: result.map(Box::new),
    })
}

fn sanitize_ws_response(
    response: &str,
    tools: &[Box<dyn tool_types::Tool>],
) -> String {
    let sanitized = channel_support::format::sanitize_visible_channel_response(&session_engine::child_agent::history::visible_answer_from_execution_output(response), tools);
    if sanitized.is_empty() && !response.trim().is_empty() {
        "I encountered malformed tool-call output and could not produce a safe reply. Please try again."
            .to_string()
    } else {
        sanitized
    }
}

fn finalize_ws_response(
    response: &str,
    _history: &[ChatMessage],
    tools: &[Box<dyn tool_types::Tool>],
) -> String {
    let sanitized = sanitize_ws_response(response, tools);
    if !sanitized.trim().is_empty() {
        return sanitized;
    }

    EMPTY_WS_RESPONSE_FALLBACK.to_string()
}

fn parse_tool_completion_payload(raw: &str) -> Option<(String, Option<u64>)> {
    let trimmed = raw.trim();
    let (name_part, duration_part) = trimmed.rsplit_once(" (")?;
    let duration_part = duration_part.strip_suffix(')')?;
    let secs = duration_part.strip_suffix('s').and_then(|value| value.parse::<u64>().ok());
    Some((name_part.trim().to_string(), secs))
}

pub fn parse_ws_delta_event(delta: &str) -> Option<WsDeltaEvent> {
    if delta == DRAFT_CLEAR_SENTINEL {
        return None;
    }

    if let Some(progress) = delta.strip_prefix(DRAFT_PROGRESS_SENTINEL) {
        let progress = progress.trim();

        if let Some(event) = parse_ws_private_event(progress) {
            return Some(event);
        }

        if let Some(rest) = progress.strip_prefix("⏳ ") {
            let rest = rest.trim();
            if rest.is_empty() {
                return None;
            }
            let (name, hint) = match rest.split_once(':') {
                Some((name, hint)) => {
                    let hint = hint.trim();
                    (
                        name.trim().to_string(),
                        if hint.is_empty() { None } else { Some(hint.to_string()) },
                    )
                }
                None => (rest.to_string(), None),
            };
            return Some(WsDeltaEvent::ToolCall { name, hint });
        }

        if let Some(rest) = progress.strip_prefix("✅ ")
            && let Some((name, duration_secs)) = parse_tool_completion_payload(rest) {
                return Some(WsDeltaEvent::ToolResult {
                    name,
                    success: true,
                    duration_secs,
                    tool_call_id: None,
                    result: None,
                });
            }

        if let Some(rest) = progress.strip_prefix("❌ ")
            && let Some((name, duration_secs)) = parse_tool_completion_payload(rest) {
                return Some(WsDeltaEvent::ToolResult {
                    name,
                    success: false,
                    duration_secs,
                    tool_call_id: None,
                    result: None,
                });
            }

        return None;
    }

    if delta.is_empty() { None } else { Some(WsDeltaEvent::ContentChunk(delta.to_string())) }
}

async fn emit_ws_delta_event(socket: &mut WebSocket, event: WsDeltaEvent) {
    let payload = match event {
        WsDeltaEvent::ContentChunk(content) => json!({
            "type": "chunk",
            "content": content,
        }),
        WsDeltaEvent::ToolCall { name, hint } => json!({
            "type": "tool_call",
            "name": name,
            "args": {
                "hint": hint,
            },
        }),
        WsDeltaEvent::ToolResult { name, success, duration_secs, tool_call_id, result } => {
            let status = if success { "ok" } else { "error" };
            let output = match duration_secs {
                Some(secs) => format!("{status} ({secs}s)"),
                None => status.to_string(),
            };
            let mut payload = json!({
                "type": "tool_result",
                "name": name,
                "success": success,
                "duration_secs": duration_secs,
                "output": output,
            });
            if let Some(tool_call_id) = tool_call_id {
                payload["tool_call_id"] = Value::String(tool_call_id);
            }
            if let Some(result) = result
                && let Ok(value) = serde_json::to_value(result)
            {
                payload["result"] = value;
            }
            payload
        }
    };

    let _ = socket.send(Message::Text(payload.to_string().into())).await;
}

pub async fn handle_ws_chat<H: GatewayWsHost>(
    State(state): State<AppState<H>>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    if state.pairing.auth_enabled() {
        let skey = extract_ws_auth_skey(&headers).unwrap_or_default();
        if !state.pairing.is_authenticated(&skey) {
            return (
                axum::http::StatusCode::UNAUTHORIZED,
                "Unauthorized — provide Authorization: Bearer <skey> or Sec-WebSocket-Protocol: vibewindow.v1, bearer.<skey>",
            )
                .into_response();
        }
    }

    ws.protocols([WS_CHAT_SUBPROTOCOL])
        .on_upgrade(move |socket| handle_socket::<H>(socket, state))
        .into_response()
}

async fn handle_socket<H: GatewayWsHost>(mut socket: WebSocket, state: AppState<H>) {
    let mut history = match H::initial_history(&state) {
        Ok(history) => history,
        Err(error) => {
            let message = serde_json::json!({"type": "error", "message": error.to_string()});
            let _ = socket.send(Message::Text(message.to_string().into())).await;
            return;
        }
    };

    let (approval_manager, security) = {
        let config_guard = state.config.lock();
        (
            Arc::new(ApprovalManager::from_config(&config_guard.autonomy)),
            Arc::new(SecurityPolicy::from_configs(
                &config_guard.autonomy,
                &config_guard.security,
                &config_guard.workspace_dir,
            )),
        )
    };

    while let Some(msg) = socket.recv().await {
        let msg = match msg {
            Ok(Message::Text(text)) => text,
            Ok(Message::Close(_)) | Err(_) => break,
            _ => continue,
        };

        let parsed: serde_json::Value = match serde_json::from_str(&msg) {
            Ok(v) => v,
            Err(_) => {
                let err = serde_json::json!({"type": "error", "message": "Invalid JSON"});
                let _ = socket.send(Message::Text(err.to_string().into())).await;
                continue;
            }
        };

        let msg_type = parsed["type"].as_str().unwrap_or("");
        if msg_type != "message" {
            continue;
        }

        let content = parsed["content"].as_str().unwrap_or("").to_string();
        if content.is_empty() {
            continue;
        }

        history.push(ChatMessage::user(&content));

        let provider_label =
            state.config.lock().default_provider.clone().unwrap_or_else(|| "unknown".to_string());

        let _ = state.event_tx.send(serde_json::json!({
            "type": "agent_start",
            "provider": provider_label,
            "model": state.model,
        }));

        let result = {
            let (delta_tx, mut delta_rx) = tokio::sync::mpsc::channel::<String>(128);

            let mut loop_future = std::pin::pin!(H::run_loop(
                &state,
                &mut history,
                &provider_label,
                Some(approval_manager.clone()),
                Some(security.clone()),
                Some(delta_tx),
            ));

            loop {
                tokio::select! {
                    maybe_delta = delta_rx.recv() => {
                        if let Some(delta) = maybe_delta {
                            if let Some(event) = parse_ws_delta_event(&delta) {
                                emit_ws_delta_event(&mut socket, event).await;
                            }
                        } else {
                            break loop_future.await;
                        }
                    }
                    response = &mut loop_future => {
                        while let Ok(delta) = delta_rx.try_recv() {
                            if let Some(event) = parse_ws_delta_event(&delta) {
                                emit_ws_delta_event(&mut socket, event).await;
                            }
                        }
                        break response;
                    }
                }
            }
        };

        match result {
            Ok(response) => {
                let safe_response =
                    finalize_ws_response(&response, &history, state.tools_registry_exec.as_ref());

                history.push(ChatMessage::assistant(&safe_response));

                let done = serde_json::json!({
                    "type": "done",
                    "full_response": safe_response,
                });
                let _ = socket.send(Message::Text(done.to_string().into())).await;

                let _ = state.event_tx.send(serde_json::json!({
                    "type": "agent_end",
                    "provider": provider_label,
                    "model": state.model,
                }));
            }
            Err(e) => {
                let sanitized = agent_providers::sanitize_api_error(&e.to_string());
                let err = serde_json::json!({
                    "type": "error",
                    "message": sanitized,
                });
                let _ = socket.send(Message::Text(err.to_string().into())).await;

                let _ = state.event_tx.send(serde_json::json!({
                    "type": "error",
                    "component": "ws_chat",
                    "message": sanitized,
                }));
            }
        }
    }
}

pub fn extract_ws_auth_skey(headers: &HeaderMap) -> Option<String> {
    if let Some(skey) = super::api::auth::extract_auth_skey(headers) {
        return Some(skey.to_string());
    }

    let offered =
        headers.get(header::SEC_WEBSOCKET_PROTOCOL).and_then(|value| value.to_str().ok())?;

    for protocol in offered.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(token) = protocol.strip_prefix("bearer.")
            && !token.trim().is_empty() {
                return Some(token.trim().to_string());
            }
    }

    None
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(any(test, feature = "test-support"))]
pub fn extract_ws_bearer_token(headers: &HeaderMap) -> Option<String> { extract_ws_auth_skey(headers) }
