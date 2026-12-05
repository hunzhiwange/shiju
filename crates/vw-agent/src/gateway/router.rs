//! 宿主路由组合；CORS、认证与租户中间件策略由 `agent-gateway` 持有。
//!
//! 业务路由同时挂载无前缀路径与 `/v1`，请求经过 CORS、Basic 认证、租户解析。
//! 管理认证和会话媒体路由独立挂载，媒体请求自行鉴权；CORS 使用来源白名单。

use axum::Router;
#[cfg(any(test, target_arch = "wasm32"))]
use tower_http::cors::AllowOrigin;
#[cfg(any(test, target_arch = "wasm32"))]
use tower_http::cors::Any;
#[cfg(any(test, target_arch = "wasm32"))]
use tower_http::cors::CorsLayer;

use crate::app::agent::gateway::api::handlers;

/// 组合宿主业务路由与管理认证入口，并应用网关中间件策略。
pub(crate) fn build_router(cors_whitelist: Vec<String>) -> Router {
    build_router_with_auth(cors_whitelist, management_auth_router())
}

pub(super) fn management_auth_router() -> Router {
    use crate::app::agent::flag;
    handlers::agent_apps_auth_read::router(
        flag::VIBEWINDOW_SERVER_PASSWORD.as_deref(),
        flag::VIBEWINDOW_SERVER_USERNAME.as_deref().unwrap_or("vibewindow"),
        std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(Into::into),
    )
}

pub(super) fn build_router_with_auth(cors_whitelist: Vec<String>, auth: Router) -> Router {
    agent_gateway::router::build_router_with_scoped_api(
        cors_whitelist, auth, handler_router(), handler_router(),
        super::api::voice_router(), super::api::media_router(),
    )
}

pub(crate) fn handler_router() -> Router {
    let router = Router::new().merge(handlers::global::router());
    #[cfg(unix)]
    let router = router.merge(handlers::computer_control::router());
    router
        .merge(handlers::agent_apps::router())
        .merge(handlers::app_providers::router())
        .merge(handlers::model_catalog::router())
        .merge(handlers::dynamic_tools::router())
        .merge(handlers::auth::router())
        .merge(handlers::misc::router())
        .merge(handlers::instance::router())
        .merge(handlers::config::router())
        .merge(handlers::provider::router())
        .merge(handlers::channel_qr::router())
        .merge(handlers::knowledge::router())
        .merge(handlers::file::router())
        .merge(handlers::git::router())
        .merge(handlers::project::router())
        .merge(handlers::cli_workbench::router())
        .merge(handlers::permission::router())
        .merge(handlers::question::router())
        .merge(handlers::pty::router())
        .merge(handlers::task_pool::router())
        .merge(handlers::agent_scheduler::router())
        .merge(handlers::task_lifecycle::router())
        .merge(handlers::workflow::applications_router())
        .merge(handlers::shiju_account::router())
        .merge(handlers::shiju_apps::router())
        .merge(handlers::shiju_skills::router())
        .merge(handlers::skill_market::router())
        .merge(handlers::desktop_skills::router())
        .merge(handlers::plugins::router())
        .merge(handlers::desktop::router())
}

// These tests exercise the real host route registry and middleware composition.
#[cfg(test)]
#[path = "router_tests.rs"]
mod router_tests;
