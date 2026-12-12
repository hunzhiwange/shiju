pub use agent_gateway::api::auth as auth;

pub mod handlers;

pub use agent_gateway::api::integrations as integrations;

pub use agent_gateway::api::secrets as secrets;

pub use agent_gateway::api::types as types;

pub use handlers::{
    handle_api_config_get, handle_api_config_put, handle_api_cron_add, handle_api_cron_delete,
    handle_api_cron_history, handle_api_cron_list, handle_api_cron_preview, handle_api_cron_wecom_binding, handle_api_cron_run, handle_api_cron_runs,
    handle_api_cron_update, handle_api_doctor, handle_api_health,
    handle_api_integration_credentials_put, handle_api_integrations,
    handle_api_integrations_settings, handle_api_mcp_app_call, handle_api_mcp_inspect,
    handle_api_memory_delete, handle_api_memory_list, handle_api_memory_store, handle_api_status,
    handle_api_task_pool_worktree_acquire, handle_api_task_pool_worktree_maintain,
    handle_api_task_pool_worktree_merge_lock, handle_api_task_pool_worktree_merge_unlock,
    handle_api_task_pool_worktree_recycle, handle_api_task_pool_worktree_release,
    handle_api_task_pool_worktree_slot_recycle, handle_api_task_pool_worktree_snapshot,
    handle_api_tools,
};

pub use types::{
    CronAddBody, CronUpdateBody, IntegrationCredentialsUpdateBody, MemoryQuery, MemoryStoreBody,
};

pub(crate) fn voice_router<S: Clone + Send + Sync + 'static>() -> axum::Router<S> {
    handlers::voice::router()
        .layer(axum::middleware::from_fn(crate::gateway::middleware::tenant_scope_middleware))
}

pub(crate) fn media_router<S: Clone + Send + Sync + 'static>() -> axum::Router<S> {
    #[cfg(not(target_arch = "wasm32"))]
    return handlers::media::router()
        .layer(axum::middleware::from_fn(crate::gateway::user_scope::session_user))
        .layer(axum::middleware::from_fn(crate::gateway::middleware::tenant_scope_middleware));
    #[cfg(target_arch = "wasm32")]
    axum::Router::new()
}
