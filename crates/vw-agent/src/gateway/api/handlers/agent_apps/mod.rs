use axum::Router;

pub(crate) fn router() -> Router {
    let router = Router::new()
        .merge(super::external_sessions::router())
        .merge(super::aggregation_omo::router())
        .merge(gateway_mcp::server::global_sync::router())
        .merge(gateway_mcp::server::project_mcp::router())
        .merge(lifecycle::router())
        .merge(usage_read::router_with_policy(
            std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(std::path::PathBuf::from),
        ))
        .merge(gateway_agent_apps::icons::router());
    #[cfg(target_os = "macos")]
    let router = {
        let policy = std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(std::path::PathBuf::from);
        router
            .merge(apps_usage_refresh::router_with_policy(policy.clone()))
            .merge(apps_usage_script::router_with_policy(policy))
    };
    router
}

mod access;

pub(super) mod lifecycle;

#[cfg(all(test, unix))]
mod local_access_tests;

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) use gateway_agent_apps::host_context::{
    authorize_provider_config_access, authorize_provider_login, provider_config_home,
    provider_editor_authorization, provider_editor_context, provider_preview_context,
};
#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub(super) use gateway_agent_apps::host_context::{
    authorize_provider_config_access, provider_config_home,
};
#[cfg(target_os = "macos")]
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use gateway_agent_apps::host_context::{
    claude_editor_authorization, provider_discovery_host, recover_providers_on_startup,
};
#[cfg(target_os = "macos")]
#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub(crate) use gateway_agent_apps::host_context::{
    provider_discovery_host, recover_providers_on_startup,
};

#[cfg(target_os = "macos")]
mod usage_refresh;
#[cfg(target_os = "macos")]
pub(crate) use usage_refresh::{init as init_usage_refresh, run as run_usage_refresh};

mod usage_read;

#[cfg(target_os = "macos")]
mod apps_usage_refresh;

#[cfg(target_os = "macos")]
mod usage_codex;
#[cfg(target_os = "macos")]
mod usage_native;

#[cfg(target_os = "macos")]
mod apps_usage_script;

#[cfg(target_os = "macos")]
#[cfg(any(test, target_arch = "wasm32"))]
pub(super) use access::{
    authorize_aggregation_read, authorize_aggregation_write, authorize_pi_directory,
};

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) use access::{authorize_external_history, authorize_external_history_delete};

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) use access::authorize_external_history_resume;

pub(super) use access::authorize_external_history_maintenance;

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) use access::usage_scan_targets;

pub(super) use access::ExternalHistoryInstance;

pub(super) use access::authorize_usage_ledger_read;

pub(super) use access::authorize_usage_events;
