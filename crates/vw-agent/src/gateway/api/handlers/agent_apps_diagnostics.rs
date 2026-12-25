use axum::Router;
use std::path::PathBuf;

pub(crate) fn router() -> Router {
    gateway_agent_apps::agent_apps_diagnostics::router()
}
pub(super) fn router_with_policy(policy: Option<PathBuf>) -> Router {
    gateway_agent_apps::agent_apps_diagnostics::router_with_policy(policy)
}
