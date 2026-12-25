#[cfg(test)]
use super::chat::run_gateway_chat_with_tools;
use super::state::AppState;
#[cfg(test)]
use channel_types::ChannelMessage;

use axum::{body::Bytes, extract::State, http::HeaderMap, response::Response};

#[cfg(test)]
use agent_gateway::channel_reply_fixture::{
    GatewayChatFuture, RecordingChannel, channel_message, process_channel_messages_with_chat,
};

#[cfg(test)]
fn run_gateway_chat_with_tools_boxed<'a>(
    state: &'a AppState,
    message: &'a str,
    key: &'a str,
) -> GatewayChatFuture<'a> {
    Box::pin(run_gateway_chat_with_tools(state, message, key))
}

pub async fn handle_qq_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    agent_gateway::handlers::handle_qq_webhook(
        State(state),
        headers,
        body,
        super::channel_runtime::channel_runtime,
        |ctx, msg, cancellation| {
            Box::pin(crate::channels::manager::process_channel_message(ctx, msg, cancellation))
        },
    )
    .await
}
#[cfg(test)]
#[path = "../../../libs/agent-gateway/src/handlers_tests.rs"]
mod handlers_tests;

#[cfg(test)]
use axum::{
    http::StatusCode,
    response::{IntoResponse, Json},
};
