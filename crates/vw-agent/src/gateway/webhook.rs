use super::state::AppState;
use super::types::WebhookBody;
use axum::{
    Json,
    extract::{ConnectInfo, State},
    http::HeaderMap,
    response::Response,
};
use std::net::SocketAddr;

pub async fn handle_webhook(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<Json<WebhookBody>, axum::extract::rejection::JsonRejection>,
) -> Response {
    agent_gateway::webhook::handle_webhook(
        State(state),
        ConnectInfo(peer_addr),
        headers,
        body,
        |state, message| Box::pin(super::chat::run_gateway_chat_simple(state, message)),
    )
    .await
}

#[cfg(test)]
#[path = "../../../libs/agent-gateway/src/webhook_tests.rs"]
mod webhook_tests;
