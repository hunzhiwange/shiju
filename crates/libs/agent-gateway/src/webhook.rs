use super::webhook_ingress::{WebhookState, WebhookChat};
use gateway_types::WebhookBody;
use axum::{
    Json,
    extract::{ConnectInfo, State},
    http::HeaderMap,
    response::{IntoResponse, Response},
};
use std::net::SocketAddr;

pub async fn handle_webhook<S, R: Clone, H>(
    State(state): State<WebhookState<S, R, H>>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<Json<WebhookBody>, axum::extract::rejection::JsonRejection>,
    chat: WebhookChat<S, R, H>,
) -> Response {
    super::webhook_ingress::handle_webhook_inner(state, peer_addr, headers, body, chat)
        .await
        .into_response()
}
