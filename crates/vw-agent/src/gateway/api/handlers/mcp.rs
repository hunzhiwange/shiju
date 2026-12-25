use super::mcp_host::Host;
use crate::gateway::AppState;
use axum::{
    Json,
    extract::{Query, State},
    http::HeaderMap,
    response::IntoResponse,
};
pub use gateway_mcp::server::mcp::AppToolCall;
use gateway_mcp::server::mcp::McpInspectQuery;
pub async fn handle_api_mcp_inspect(
    state: State<AppState>,
    headers: HeaderMap,
    query: Query<McpInspectQuery>,
) -> impl IntoResponse {
    gateway_mcp::server::mcp::handle_api_mcp_inspect::<Host, _, _, _>(state, headers, query).await
}
pub async fn handle_api_mcp_app_call(
    state: State<AppState>,
    headers: HeaderMap,
    body: Json<AppToolCall>,
) -> impl IntoResponse {
    gateway_mcp::server::mcp::handle_api_mcp_app_call::<Host, _, _, _>(state, headers, body).await
}
