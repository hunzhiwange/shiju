//! `POST /webhook` 的宿主适配；skey 与 Webhook 密钥验证由 `agent-gateway` 的
//! `webhook_ingress` 完成，宿主注入实际对话执行入口。

use super::state::AppState;
use super::types::WebhookBody;
use axum::{
    Json,
    extract::{ConnectInfo, State},
    http::HeaderMap,
    response::Response,
};
use std::net::SocketAddr;

/// 将请求及 JSON 解析错误交给网关入口统一验证并生成响应。
pub async fn handle_webhook(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<Json<WebhookBody>, axum::extract::rejection::JsonRejection>,
) -> Response {
    agent_gateway::webhook::handle_webhook(State(state), ConnectInfo(peer_addr), headers, body, |state, message| Box::pin(super::chat::run_gateway_chat_simple(state, message))).await
}

#[cfg(test)]
#[path = "../../../libs/agent-gateway/src/webhook_tests.rs"]
mod webhook_tests;
