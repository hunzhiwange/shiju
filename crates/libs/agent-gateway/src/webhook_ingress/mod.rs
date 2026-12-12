use super::chat::sanitize_gateway_response;
use gateway_types::state::{AppState, GatewayChannels};
pub type WebhookState<S, R, H> = AppState<S, GatewayChannels<R>, H>;
pub type WebhookChat<S, R, H> = for<'a> fn(&'a WebhookState<S, R, H>, &'a str) -> std::pin::Pin<Box<dyn std::future::Future<Output = anyhow::Result<String>> + Send + 'a>>;
use super::util::webhook_memory_key;
use gateway_types::{RATE_LIMIT_WINDOW_SECS, WebhookBody};
use super::util::{client_key_from_request, hash_webhook_secret};
use memory_types::memory::MemoryCategory;
use agent_providers as providers;
use gateway_pairing::pairing::constant_time_eq;
use axum::{
    Json,
    extract::rejection::JsonRejection,
    http::{HeaderMap, StatusCode},
};
use serde_json::Value;
use std::net::SocketAddr;
use std::time::Instant;

struct WebhookTelemetry {
    provider_label: String,
    model_label: String,
    started_at: Instant,
}

impl WebhookTelemetry {
    fn start<S, R: Clone, H>(state: &WebhookState<S, R, H>) -> Self {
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

        Self { provider_label, model_label, started_at }
    }

    fn finish_success<S, R: Clone, H>(self, state: &WebhookState<S, R, H>) {
        let duration = self.started_at.elapsed();

        state.observer.record_event(
            &observer_types::ObserverEvent::LlmResponse {
                provider: self.provider_label.clone(),
                model: self.model_label.clone(),
                duration,
                success: true,
                error_message: None,
                input_tokens: None,
                output_tokens: None,
                cached_tokens: None,
                reasoning_tokens: None,
            },
        );
        state.observer.record_metric(
            &observer_types::ObserverMetric::RequestLatency(duration),
        );
        state.observer.record_event(&observer_types::ObserverEvent::AgentEnd {
            provider: self.provider_label,
            model: self.model_label,
            duration,
            tokens_used: None,
            cost_usd: None,
        });
    }

    fn finish_error<S, R: Clone, H>(self, state: &WebhookState<S, R, H>, error_message: &str) {
        let duration = self.started_at.elapsed();
        let sanitized = error_message.to_string();

        state.observer.record_event(
            &observer_types::ObserverEvent::LlmResponse {
                provider: self.provider_label.clone(),
                model: self.model_label.clone(),
                duration,
                success: false,
                error_message: Some(sanitized.clone()),
                input_tokens: None,
                output_tokens: None,
                cached_tokens: None,
                reasoning_tokens: None,
            },
        );
        state.observer.record_metric(
            &observer_types::ObserverMetric::RequestLatency(duration),
        );
        state.observer.record_event(&observer_types::ObserverEvent::Error {
            component: "gateway".to_string(),
            message: sanitized.clone(),
        });
        state.observer.record_event(&observer_types::ObserverEvent::AgentEnd {
            provider: self.provider_label,
            model: self.model_label,
            duration,
            tokens_used: None,
            cost_usd: None,
        });
    }
}

pub async fn handle_webhook_inner<S, R: Clone, H>(
    state: WebhookState<S, R, H>,
    peer_addr: SocketAddr,
    headers: HeaderMap,
    body: Result<Json<WebhookBody>, JsonRejection>,
    chat: WebhookChat<S, R, H>,
) -> (StatusCode, Json<Value>) {
    if let Some(response) = enforce_rate_limit(&state, peer_addr, &headers) {
        return response;
    }

    if let Some(response) = authorize_webhook_request(&state, peer_addr, &headers) {
        return response;
    }

    let webhook_body = match parse_webhook_body(body) {
        Ok(webhook_body) => webhook_body,
        Err(response) => return response,
    };

    if let Some(response) = enforce_idempotency(&state, &headers) {
        return response;
    }

    maybe_persist_inbound_message(&state, &webhook_body.message).await;

    let telemetry = WebhookTelemetry::start(&state);

    match chat(&state, &webhook_body.message).await {
        Ok(response) => {
            let safe_response =
                sanitize_gateway_response(&response, state.tools_registry_exec.as_ref());
            telemetry.finish_success(&state);
            let body = serde_json::json!({"response": safe_response, "model": state.model});
            (StatusCode::OK, Json(body))
        }
        Err(error) => {
            let sanitized = providers::sanitize_api_error(&error.to_string());
            telemetry.finish_error(&state, &sanitized);
            tracing::error!("Webhook provider error: {}", sanitized);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": "LLM request failed"})),
            )
        }
    }
}

pub fn enforce_rate_limit<S, R: Clone, H>(
    state: &WebhookState<S, R, H>,
    peer_addr: SocketAddr,
    headers: &HeaderMap,
) -> Option<(StatusCode, Json<Value>)> {
    let rate_key = client_key_from_request(Some(peer_addr), headers, state.trust_forwarded_headers);
    if state.rate_limiter.allow_webhook(&rate_key) {
        return None;
    }

    tracing::warn!("/webhook rate limit exceeded");
    Some((
        StatusCode::TOO_MANY_REQUESTS,
        Json(serde_json::json!({
            "error": "Too many webhook requests. Please retry later.",
            "retry_after": RATE_LIMIT_WINDOW_SECS,
        })),
    ))
}

pub fn authorize_webhook_request<S, R: Clone, H>(
    state: &WebhookState<S, R, H>,
    peer_addr: SocketAddr,
    headers: &HeaderMap,
) -> Option<(StatusCode, Json<Value>)> {
    let channels = state.channels.lock().clone();
    if channels.webhook_disabled {
        return Some((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(
                serde_json::json!({"error": "Webhook credentials unavailable; repair channel configuration"}),
            ),
        ));
    }
    if !state.pairing.auth_enabled()
        && channels.webhook_secret_hash.is_none()
        && !peer_addr.ip().is_loopback()
    {
        tracing::warn!(
            "Webhook: rejected unauthenticated non-loopback request (gateway auth disabled and no webhook secret configured)"
        );
        return Some((
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({
                "error": "Unauthorized — configure gateway auth or X-Webhook-Secret for non-local webhook access"
            })),
        ));
    }

    if state.pairing.auth_enabled() {
        let skey = super::api::auth::extract_auth_skey(headers).unwrap_or("");
        if !state.pairing.is_authenticated(skey) {
            tracing::warn!("Webhook: rejected — invalid gateway skey");
            return Some((
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({
                    "error": "Unauthorized — send a valid skey as Authorization: Bearer <skey>"
                })),
            ));
        }
    }

    if let Some(ref secret_hash) = channels.webhook_secret_hash {
        match extract_webhook_secret_header_hash(headers) {
            Some(header_hash) if constant_time_eq(&header_hash, secret_hash.as_ref()) => {}
            _ => {
                tracing::warn!("Webhook: rejected request — invalid or missing X-Webhook-Secret");
                return Some((
                    StatusCode::UNAUTHORIZED,
                    Json(serde_json::json!({
                        "error": "Unauthorized — invalid or missing X-Webhook-Secret header"
                    })),
                ));
            }
        }
    }

    None
}

pub fn parse_webhook_body(
    body: Result<Json<WebhookBody>, JsonRejection>,
) -> Result<WebhookBody, (StatusCode, Json<Value>)> {
    match body {
        Ok(Json(webhook_body)) => Ok(webhook_body),
        Err(error) => {
            tracing::warn!("Webhook JSON parse error: {error}");
            Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": "Invalid JSON body. Expected: {\"message\": \"...\"}"
                })),
            ))
        }
    }
}

pub fn enforce_idempotency<S, R: Clone, H>(state: &WebhookState<S, R, H>, headers: &HeaderMap) -> Option<(StatusCode, Json<Value>)> {
    let idempotency_key = extract_idempotency_key(headers)?;

    if state.idempotency_store.record_if_new(idempotency_key) {
        return None;
    }

    tracing::info!("Webhook duplicate ignored (idempotency key: {idempotency_key})");
    Some((
        StatusCode::OK,
        Json(serde_json::json!({
            "status": "duplicate",
            "idempotent": true,
            "message": "Request already processed for this idempotency key"
        })),
    ))
}

pub fn extract_idempotency_key(headers: &HeaderMap) -> Option<&str> {
    headers
        .get("X-Idempotency-Key")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

pub fn extract_webhook_secret_header_hash(headers: &HeaderMap) -> Option<String> {
    headers
        .get("X-Webhook-Secret")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(hash_webhook_secret)
}

pub async fn maybe_persist_inbound_message<S, R: Clone, H>(state: &WebhookState<S, R, H>, message: &str) {
    if !state.auto_save {
        return;
    }

    let key = webhook_memory_key();
    let _ = state.mem.store(&key, message, MemoryCategory::Conversation, None).await;
}
