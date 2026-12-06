//! Real scheduler gateway executor binding and host acceptance fixtures.
use std::sync::{Arc, LazyLock};
use axum::Router;
use crate::agent_scheduler::runner::gateway_executor::SchedulerGatewayHost;
type StoreBackedAgentSchedulerGateway = gateway_agent_scheduler::store_gateway::StoreBackedAgentSchedulerGateway<SchedulerGatewayHost>;
type SharedAgentSchedulerGateway = Arc<dyn gateway_agent_scheduler::AgentSchedulerGateway>;

static SCHEDULER: LazyLock<Arc<StoreBackedAgentSchedulerGateway>> = LazyLock::new(|| {
    Arc::new(StoreBackedAgentSchedulerGateway::default()
        .with_background_runtime(tokio::runtime::Handle::current()))
});

pub(crate) fn scheduler() -> &'static dyn gateway_agent_scheduler::AgentSchedulerGateway {
    SCHEDULER.as_ref()
}

pub(crate) fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    router_with_gateway(SCHEDULER.clone())
}

pub(crate) async fn run_one_shot_schedule() {
    SCHEDULER.run_one_shot_schedule().await;
}

fn router_with_gateway<S: Clone + Send + Sync + 'static>(gateway: SharedAgentSchedulerGateway) -> Router<S> {
    let copy = gateway_agent_scheduler::task_copy_router(gateway.clone());
    let router = gateway_agent_scheduler::router_with_gateway(gateway).merge(copy)
        .route_layer(axum::middleware::from_fn(crate::gateway::user_scope::session_user));
    #[cfg(test)]
    let router = router.layer(axum::middleware::from_fn(acceptance::test_default_tenant_scope));
    router
}
// Store-backed scheduling, locks and projections belong to gateway-agent-scheduler.

#[cfg(test)]
#[path = "agent_scheduler_acceptance.rs"]
mod acceptance;
