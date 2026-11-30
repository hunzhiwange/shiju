//! Webhook authentication, payload mapping and channel dispatch.
use gateway_types::AppState;
use gateway_pairing::pairing::constant_time_eq;
use super::channel_runtime::GatewayChannels;
use channel_types::{Channel, ChannelMessage, SendMessage};
use axum::{body::Bytes, extract::State, http::{HeaderMap, StatusCode}, response::{IntoResponse, Json, Response}};
use std::sync::Arc;
use channel_support::runtime_state::ChannelRuntimeContext;
type ChannelRuntime<E, H> = fn(&AppState<E, GatewayChannels, H>) -> anyhow::Result<Arc<ChannelRuntimeContext>>;
pub type ChannelDispatch = fn(Arc<ChannelRuntimeContext>, ChannelMessage, tokio_util::sync::CancellationToken) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>;
async fn process_channel_messages<E, H, C>(
    state: &AppState<E, GatewayChannels, H>,
    channel: &std::sync::Arc<C>,
    messages: &[ChannelMessage],
    runtime: ChannelRuntime<E, H>,
    dispatch: ChannelDispatch,
) where
    C: Channel + 'static,
{
    for msg in messages {
        let runtime = match runtime(state) {
            Ok(runtime) => runtime,
            Err(error) => {
                tracing::warn!("Unable to initialize webhook channel runtime: {error}");
                let _ = channel
                    .send(
                        &SendMessage::new("通道运行时不可用，请稍后重试。", &msg.reply_target)
                            .in_thread(msg.thread_ts.clone()),
                    )
                    .await;
                continue;
            }
        };
        let mut ctx = runtime.as_ref().clone();
        ctx.channels_by_name = std::sync::Arc::new(std::collections::HashMap::from([(
            channel_support::scope::channel_instance_key(&msg.channel, &msg.instance_id),
            channel.clone() as std::sync::Arc<dyn Channel>,
        )]));
        // Webhook 自身已持有较大的请求状态，不把完整会话 Future 内联到 HTTP Future。
        Box::pin(dispatch(
            std::sync::Arc::new(ctx),
            msg.clone(),
            tokio_util::sync::CancellationToken::new(),
        ))
        .await;
    }
}

/// 验证并处理 QQ 机器人 Webhook 消息。
pub async fn handle_qq_webhook<E, H>(
    State(state): State<AppState<E, GatewayChannels, H>>,
    headers: HeaderMap,
    body: Bytes,
 runtime: ChannelRuntime<E, H>, dispatch: ChannelDispatch) -> Response {
    let channels = state.channels.lock().clone();
    let Some(ref qq) = channels.qq else {
        return (StatusCode::NOT_FOUND, Json(serde_json::json!({"error": "QQ not configured"})))
            .into_response();
    };

    if !channels.qq_webhook_enabled {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error": "QQ webhook mode not enabled"})),
        )
            .into_response();
    }

    let app_id_header =
        headers.get("X-Bot-Appid").and_then(|v| v.to_str().ok()).map(str::trim).unwrap_or("");
    if !app_id_header.is_empty() && !constant_time_eq(app_id_header, qq.app_id()) {
        tracing::warn!("QQ webhook rejected due to mismatched X-Bot-Appid");
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({"error": "Invalid X-Bot-Appid"})),
        )
            .into_response();
    }

    let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&body) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "Invalid JSON payload"})),
        )
            .into_response();
    };

    if let Some(validation_response) = qq.build_webhook_validation_response(&payload) {
        tracing::info!("QQ webhook validation challenge accepted");
        return (StatusCode::OK, Json(validation_response)).into_response();
    }

    let messages = qq.parse_webhook_payload(&payload).await;
    if messages.is_empty() {
        return (StatusCode::OK, Json(serde_json::json!({"status": "ok"}))).into_response();
    }

    process_channel_messages(&state, qq, &messages, runtime, dispatch)
    .await;

    (StatusCode::OK, Json(serde_json::json!({"status": "ok"}))).into_response()
}
