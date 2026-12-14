use super::LarkChannel;
use super::ack::random_lark_ack_reaction;
use axum::{Json, Router, extract::State, routing::post};
use std::sync::Arc;

#[derive(Clone)]
struct AppState {
    verification_token: String,
    channel: Arc<LarkChannel>,
    tx: tokio::sync::mpsc::Sender<super::ChannelMessage>,
}

fn build_app_state(
    channel: &LarkChannel,
    tx: tokio::sync::mpsc::Sender<super::ChannelMessage>,
) -> AppState {
    AppState {
        verification_token: channel.verification_token.clone(),
        channel: Arc::new(channel.clone()),
        tx,
    }
}

fn build_lark_webhook_router(state: AppState) -> Router {
    Router::new().route("/lark", post(handle_event)).with_state(state)
}

async fn handle_event(
    State(state): State<AppState>,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;

    if let Some(challenge) = payload.get("challenge").and_then(|c| c.as_str()) {
        let token_ok = payload
            .get("token")
            .and_then(|t| t.as_str())
            .is_none_or(|t| t == state.verification_token);

        if !token_ok {
            return (StatusCode::FORBIDDEN, "invalid token").into_response();
        }

        let resp = serde_json::json!({ "challenge": challenge });
        return (StatusCode::OK, Json(resp)).into_response();
    }

    let messages = state.channel.parse_event_payload_async(&payload).await;

    if !messages.is_empty()
        && let Some(message_id) =
            payload.pointer("/event/message/message_id").and_then(|m| m.as_str())
        {
            let ack_text = messages.first().map_or("", |msg| msg.content.as_str());
            let ack_emoji = random_lark_ack_reaction(payload.get("event"), ack_text).to_string();
            spawn_ack_reaction(Arc::clone(&state.channel), message_id.to_string(), ack_emoji);
        }

    for msg in messages {
        if state.tx.send(msg).await.is_err() {
            tracing::warn!("Lark: message channel closed");
            break;
        }
    }

    (StatusCode::OK, "ok").into_response()
}

#[cfg(not(test))]
fn spawn_ack_reaction(channel: Arc<LarkChannel>, message_id: String, ack_emoji: String) {
    tokio::spawn(async move {
        channel.try_add_ack_reaction(&message_id, &ack_emoji).await;
    });
}

#[cfg(test)]
fn spawn_ack_reaction(_channel: Arc<LarkChannel>, _message_id: String, _ack_emoji: String) {}

impl LarkChannel {
    pub async fn listen_http(
        &self,
        tx: tokio::sync::mpsc::Sender<super::ChannelMessage>,
    ) -> anyhow::Result<()> {
        self.ensure_bot_open_id().await;

        let port = self.port.ok_or_else(|| {
            anyhow::anyhow!("Feishu webhook mode requires `port` to be set in [channels_config.feishu]")
        })?;

        let state = build_app_state(self, tx);

        let app = build_lark_webhook_router(state);

        let addr = std::net::SocketAddr::from(([0, 0, 0, 0], port));
        tracing::info!("Lark event callback server listening on {addr}");

        let listener = tokio::net::TcpListener::bind(addr).await?;

        Ok(axum::serve(listener, app).await?)
    }
}

#[cfg(test)]
#[path = "webhook_tests.rs"]
mod webhook_tests;
