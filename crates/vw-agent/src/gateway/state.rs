use crate::agent::loop_::query_engine::QueryEngine;
use parking_lot::Mutex;
use std::{collections::HashMap, sync::Arc};
use vw_api_transport::id::TenantScope;

pub(crate) type SharedQueryEngine = Arc<tokio::sync::Mutex<QueryEngine>>;
pub(crate) type SessionQueryEngineStore =
    Arc<tokio::sync::Mutex<HashMap<(TenantScope, String), SharedQueryEngine>>>;
pub(crate) type GatewayChannels = gateway_types::state::GatewayChannels<
    Arc<Mutex<HashMap<TenantScope, Arc<crate::channels::ChannelRuntimeContext>>>>,
>;
pub type AppState = gateway_types::state::AppState<
    SessionQueryEngineStore,
    GatewayChannels,
    crate::hooks::HookRuntime,
>;

#[cfg(test)]
#[path = "state_tests.rs"]
mod state_tests;
