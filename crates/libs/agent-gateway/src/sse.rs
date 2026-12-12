use gateway_types::AppState;
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{
        IntoResponse,
        sse::{Event, KeepAlive, Sse},
    },
};
use std::convert::Infallible;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;

pub async fn handle_sse_events<S, C, H>(
    State(state): State<AppState<S, C, H>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if state.pairing.auth_enabled()
        && gateway_types::auth::extract_auth_skey(&headers)
            .is_none_or(|skey| !state.pairing.is_authenticated(skey))
    {
        return (StatusCode::UNAUTHORIZED, "Unauthorized — provide Authorization: Bearer <skey>")
            .into_response();
    }

    let rx = state.event_tx.subscribe();

    let stream = BroadcastStream::new(rx).filter_map(
        |result: Result<
            serde_json::Value,
            tokio_stream::wrappers::errors::BroadcastStreamRecvError,
        >| {
            match result {
                Ok(value) => Some(Ok::<_, Infallible>(Event::default().data(value.to_string()))),
                Err(_) => None,
            }
        },
    );

    Sse::new(stream).keep_alive(KeepAlive::default()).into_response()
}

pub struct BroadcastObserver {
    inner: Box<dyn observer_types::Observer>,
    tx: tokio::sync::broadcast::Sender<serde_json::Value>,
}

impl BroadcastObserver {
    pub fn new(
        inner: Box<dyn observer_types::Observer>,
        tx: tokio::sync::broadcast::Sender<serde_json::Value>,
    ) -> Self {
        Self { inner, tx }
    }
}

impl observer_types::Observer for BroadcastObserver {
    fn record_event(&self, event: &observer_types::ObserverEvent) {
        self.inner.record_event(event);

        let json = match event {
            observer_types::ObserverEvent::LlmRequest {
                provider, model, ..
            } => serde_json::json!({
                "type": "llm_request",
                "provider": provider,
                "model": model,
                "timestamp": chrono::Utc::now().to_rfc3339(),
            }),

            observer_types::ObserverEvent::ToolCall {
                tool,
                duration,
                success,
            } => serde_json::json!({
                "type": "tool_call",
                "tool": tool,
                "duration_ms": duration.as_millis(),
                "success": success,
                "timestamp": chrono::Utc::now().to_rfc3339(),
            }),

            observer_types::ObserverEvent::ToolCallStart { tool } => {
                serde_json::json!({
                    "type": "tool_call_start",
                    "tool": tool,
                    "timestamp": chrono::Utc::now().to_rfc3339(),
                })
            }

            observer_types::ObserverEvent::Error { component, message } => {
                serde_json::json!({
                    "type": "error",
                    "component": component,
                    "message": message,
                    "timestamp": chrono::Utc::now().to_rfc3339(),
                })
            }

            observer_types::ObserverEvent::AgentStart { provider, model } => {
                serde_json::json!({
                    "type": "agent_start",
                    "provider": provider,
                    "model": model,
                    "timestamp": chrono::Utc::now().to_rfc3339(),
                })
            }

            observer_types::ObserverEvent::AgentEnd {
                provider,
                model,
                duration,
                tokens_used,
                cost_usd,
            } => serde_json::json!({
                "type": "agent_end",
                "provider": provider,
                "model": model,
                "duration_ms": duration.as_millis(),
                "tokens_used": tokens_used,
                "cost_usd": cost_usd,
                "timestamp": chrono::Utc::now().to_rfc3339(),
            }),

            _ => return,
        };

        let _ = self.tx.send(json);
    }

    fn record_metric(&self, metric: &observer_types::ObserverMetric) {
        self.inner.record_metric(metric);
    }

    fn flush(&self) {
        self.inner.flush();
    }

    fn name(&self) -> &str {
        "gateway_broadcast"
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(test)]
#[path = "sse_tests.rs"]
mod sse_tests;
