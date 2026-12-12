mod agent;
pub(crate) mod agent_apps;
pub mod agent_apps_diagnostic_executors;
pub use agent_gateway::agent_apps_diagnostic_jobs as agent_apps_diagnostic_jobs;
pub mod api;
pub(crate) mod approval_state;
mod bootstrap;
mod channel_reload;
mod channel_runtime;
mod chat;
mod error;
mod handlers;
mod health;
mod instance;
mod limits;
mod middleware;
#[cfg(test)]
mod mod_tests;
mod openai_compat;
mod options;
#[cfg(test)]
mod pairing;
mod router;
#[cfg(test)]
pub(crate) use bootstrap::dynamic_tools_acceptance_router;
mod runtime;
pub(crate) mod settings_store;
pub mod sse;
mod state;
mod types;
mod util;
mod user_scope;
mod webhook;
#[cfg(test)]
mod webhook_ingress;
pub mod ws;

pub(crate) use bootstrap::run_gateway_until;
pub use bootstrap::{GatewayBindError, GatewayRouteEntry, documented_gateway_routes, run_gateway};
pub use error::ApiError;
pub use limits::{
    GatewayRateLimiter, IDEMPOTENCY_MAX_KEYS_DEFAULT, IdempotencyStore,
    RATE_LIMIT_MAX_KEYS_DEFAULT, RATE_LIMIT_WINDOW_SECS, RATE_LIMITER_SWEEP_INTERVAL_SECS,
    SlidingWindowRateLimiter,
};
pub use options::ServeOptions;
pub use runtime::serve;
pub use runtime::start;
pub use state::AppState;
pub use types::{AgentBody, WebhookBody};
pub use util::{
    client_key_from_request, forwarded_client_ip, hash_webhook_secret, normalize_max_keys, parse_client_ip, qq_memory_key, webhook_memory_key, };

pub use agent_gateway::request_policy::{
    MAX_BODY_SIZE, REQUEST_TIMEOUT_SECS, WORKFLOW_CHAT_MESSAGES_TIMEOUT_SECS,
};
use agent_gateway::request_policy::{request_timeout_middleware, skey_auth_middleware};

#[cfg(test)]
#[path = "../../../libs/agent-gateway/src/recovery_window_tests.rs"]
mod recovery_window_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn wecom_acceptance_router(
    state: AppState,
    agent: axum::Router<AppState>,
    assets: axum::Router<AppState>,
) -> axum::Router<AppState> {
    bootstrap::client_router(state, agent, assets)
}

#[cfg(test)]
#[path = "../../../libs/agent-gateway/src/deepagents_window_tests.rs"]
mod deepagents_window_tests;
