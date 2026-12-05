//! Web 仪表盘 REST API 的宿主入口，组合领域处理器与共享协议类型。
//!
//! 网关启用鉴权时，`/api/*` 请求通过 `Authorization: Bearer <skey>` 验证。

/// 身份认证与授权子模块
///
/// 提供 skey Bearer 验证等安全相关功能。
pub use agent_gateway::api::auth as auth;

/// 核心 API 处理函数子模块
///
/// 包含所有 REST API 端点的处理函数实现。
pub mod handlers;

/// 第三方集成配置子模块
///
/// 管理 Telegram、Slack、Discord 等外部通道的集成配置。
pub use agent_gateway::api::integrations as integrations;

/// 敏感信息管理子模块
///
/// 提供密钥、凭证等敏感数据的安全存储与访问接口。
pub use agent_gateway::api::secrets as secrets;

/// API 数据类型定义子模块
///
/// 定义 API 请求体、响应体及共享数据结构。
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

/// Independently authenticated voice routes, mounted at the contract's /api prefix.
pub(crate) fn voice_router<S: Clone + Send + Sync + 'static>() -> axum::Router<S> {
    handlers::voice::router()
        .layer(axum::middleware::from_fn(crate::gateway::middleware::tenant_scope_middleware))
}

/// Session media routes use the same tenant boundary as voice and authenticate each request.
pub(crate) fn media_router<S: Clone + Send + Sync + 'static>() -> axum::Router<S> {
    #[cfg(not(target_arch = "wasm32"))]
    return handlers::media::router()
        .layer(axum::middleware::from_fn(crate::gateway::user_scope::session_user))
        .layer(axum::middleware::from_fn(crate::gateway::middleware::tenant_scope_middleware));
    #[cfg(target_arch = "wasm32")]
    axum::Router::new()
}
