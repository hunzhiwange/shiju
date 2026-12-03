//! Compose native application lifecycle operations.
pub(super) use gateway_agent_apps::lifecycle::status;

pub(super) fn router() -> axum::Router {
    router_with_policy(
        std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(std::path::PathBuf::from),
    )
}

pub(super) fn router_with_policy(policy: Option<std::path::PathBuf>) -> axum::Router {
    gateway_agent_apps::lifecycle::router_with_policy(policy)
}
