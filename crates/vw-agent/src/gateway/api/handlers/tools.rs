//! Tool routes assembled with the existing host authentication and diagnostics.

use crate::app::agent::gateway::AppState;
use axum::{
    extract::State, http::HeaderMap, response::IntoResponse,
};
use tool_assembly::{
    discovery::ToolDiscoveryCatalog,
    tool_search::{TOOL_SEARCH_ID, ToolSearchTool},
};

pub async fn handle_api_tools(state: State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(error) = agent_gateway::api::auth::require_auth(&state.0, &headers) {
        return error.into_response();
    }

    let items = state
        .tools_registry
        .iter()
        .filter(|spec| spec.id != config_tools::COMPUTER_CONTROL_TOOL_ID)
        .map(|spec| spec.to_dto());
    #[cfg(unix)]
    let items = items.chain(
        crate::tools::computer_control::enabled_tool(None).map(|tool| tool.spec().to_dto()),
    );
    let mut items: Vec<_> = items.collect();
    // Settings can enable search before a session has any deferred tools.
    if !items.iter().any(|item| item.id.0 == TOOL_SEARCH_ID) {
        let catalog = ToolDiscoveryCatalog::new(Vec::new());
        items.push(ToolSearchTool::new(&catalog).spec().to_dto());
    }
    axum::Json(vw_api_tools::ListToolSpecsResponse { items }).into_response()
}

pub async fn handle_api_doctor(state: State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    agent_gateway::api::tools::handle_api_doctor(state, headers).await
}
