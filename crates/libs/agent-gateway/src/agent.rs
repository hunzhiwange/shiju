use gateway_types::RATE_LIMIT_WINDOW_SECS;

use gateway_types::AppState;
use gateway_types::AgentBody;

use memory_types::memory::MemoryCategory;
use axum::{
    extract::{ConnectInfo, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
};
use std::net::SocketAddr;
use std::time::Instant;

pub async fn handle_agent<S, C, H, Host: AgentHost<S, C, H>>(
    State(state): State<AppState<S, C, H>>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<Json<AgentBody>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let rate_key = Host::client_key_from_request(
        Some(peer_addr),
        &headers,
        state.trust_forwarded_headers,
    );

    if !state.rate_limiter.allow_webhook(&rate_key) {
        tracing::warn!("/agent rate limit exceeded");
        let err = serde_json::json!({
            "error": "Too many agent requests. Please retry later.",
            "retry_after": RATE_LIMIT_WINDOW_SECS,
        });
        return (StatusCode::TOO_MANY_REQUESTS, Json(err)).into_response();
    }

    if let Err(err) = Host::require_auth(&state, &headers) {
        return err.into_response();
    }

    let Json(agent_body) = match body {
        Ok(b) => b,
        Err(e) => {
            tracing::warn!("/agent JSON parse error: {e}");
            let err = serde_json::json!({
                "error": "Invalid JSON body. Expected: {\"message\": \"...\"}"
            });
            return (StatusCode::BAD_REQUEST, Json(err)).into_response();
        }
    };

    let message = agent_body.message.trim();
    if message.is_empty() {
        let err = serde_json::json!({
            "error": "message must not be empty"
        });
        return (StatusCode::BAD_REQUEST, Json(err)).into_response();
    }

    let key = format!("webhook_msg_{}", uuid::Uuid::new_v4());
    if state.auto_save {
        let _ = state.mem.store(&key, message, MemoryCategory::Conversation, None).await;
    }

    let provider_label =
        state.config.lock().default_provider.clone().unwrap_or_else(|| "unknown".to_string());
    let model_label = state.model.clone();
    let started_at = Instant::now();

    state.observer.record_event(&observer_types::ObserverEvent::AgentStart {
        provider: provider_label.clone(),
        model: model_label.clone(),
    });
    state.observer.record_event(&observer_types::ObserverEvent::LlmRequest {
        provider: provider_label.clone(),
        model: model_label.clone(),
        messages_count: 1,
    });

    let response = match Host::run_agent_chat(&state, message, &key).await {
        Ok(response) => {
            let safe = Host::sanitize_gateway_response(&response, state.tools_registry_exec.as_ref());

            state.observer.record_event(
                &observer_types::ObserverEvent::LlmResponse {
                    provider: provider_label.clone(),
                    model: model_label.clone(),
                    duration: started_at.elapsed(),
                    success: true,
                    error_message: None,
                    input_tokens: None,
                    output_tokens: None,
                    cached_tokens: None,
                    reasoning_tokens: None,
                },
            );

            state
                .observer
                .record_event(&observer_types::ObserverEvent::TurnComplete);
            safe
        }
        Err(e) => {
            let sanitized = agent_providers::sanitize_api_error(&e.to_string());

            state.observer.record_event(
                &observer_types::ObserverEvent::LlmResponse {
                    provider: provider_label.clone(),
                    model: model_label.clone(),
                    duration: started_at.elapsed(),
                    success: false,
                    error_message: Some(sanitized.clone()),
                    input_tokens: None,
                    output_tokens: None,
                    cached_tokens: None,
                    reasoning_tokens: None,
                },
            );

            let err = serde_json::json!({
                "error": format!("Provider error: {sanitized}")
            });
            return (StatusCode::BAD_GATEWAY, Json(err)).into_response();
        }
    };

    state.observer.record_event(&observer_types::ObserverEvent::AgentEnd {
        provider: provider_label,
        model: model_label,
        duration: started_at.elapsed(),
        tokens_used: None,
        cost_usd: None,
    });

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "response": response
        })),
    )
        .into_response()
}


pub trait AgentHost<S, C, H> {
    fn client_key_from_request(peer: Option<SocketAddr>, headers: &HeaderMap, trust_forwarded: bool) -> String;
    fn require_auth(state: &AppState<S, C, H>, headers: &HeaderMap)
        -> Result<(), (StatusCode, Json<serde_json::Value>)>;
    fn sanitize_gateway_response(response: &str, tools: &[Box<dyn tool_types::Tool>]) -> String;
    fn run_agent_chat<'a>(state: &'a AppState<S, C, H>, message: &'a str, key: &'a str)
        -> futures_util::future::BoxFuture<'a, anyhow::Result<String>>;
}
