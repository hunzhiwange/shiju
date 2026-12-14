use crate::app::agent::gateway::AppState;
use axum::{extract::State, http::HeaderMap, response::IntoResponse};

pub async fn handle_api_status(state: State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    gateway_status::handle_api_status(state, headers, super::super::auth::require_auth).await
}

pub async fn handle_api_health(state: State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    gateway_status::handle_api_health(state, headers, super::super::auth::require_auth).await
}
