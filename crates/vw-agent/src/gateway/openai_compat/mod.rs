use super::AppState;
#[cfg(any(test, target_arch = "wasm32"))]
pub use agent_gateway::openai_compat::*;
use axum::{
    extract::{ConnectInfo, State},
    http::HeaderMap,
    response::IntoResponse,
};
use std::net::SocketAddr;
pub async fn handle_v1_chat_completions(
    state: State<AppState>,
    peer: ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> impl IntoResponse {
    agent_gateway::openai_compat::handle_v1_chat_completions(
        state,
        peer,
        headers,
        body,
        super::client_key_from_request,
    )
    .await
}
pub async fn handle_v1_models(state: State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    agent_gateway::openai_compat::handle_v1_models(state, headers).await
}
