use axum::Router;
use std::sync::Arc;

use crate::app::agent::gateway::ApiError;
use crate::app::agent::gateway::state::AppState;
use crate::app::agent::tools::ToolRuntimeContext;
use vw_api_transport::TenantScope;
use vw_api_workflow::WorkflowRunRequest;
use workflow_engine::WorkflowRuntime;

pub(crate) fn router() -> Router<AppState> {
    gateway_workflow::server::router(gateway_workflow::server::RuntimeFactory(workflow_runtime))
}
pub(crate) use gateway_workflow::server::applications_router;
fn workflow_runtime(
    state: &AppState,
    tenant: TenantScope,
    request: &WorkflowRunRequest,
) -> Result<WorkflowRuntime, ApiError> {
    Ok(WorkflowRuntime {
        run_budget: workflow_engine::WorkflowRunBudget::default(),
        provider: state.provider.clone(),
        knowledge_provider: Some(Arc::new(
            agent_knowledge::runtime_store::knowledge_store_from_config(
                state.config.lock().clone(),
                &agent_paths::paths().home,
                tenant.clone(),
            )?,
        )),
        document_extractor: None,
        tool_provider: Some(Arc::new(GatewayWorkflowToolProvider {
            ctx: crate::session::ui_store::with_tenant_scope_sync(tenant.clone(), || {
                workflow_tool_runtime_context(request)
            }),
            tenant,
        })),
        agent_provider: None,
        pause_store: None,
        model: state.model.clone(),
        temperature: state.temperature,
    })
}

type GatewayWorkflowToolProvider = gateway_workflow::tool_provider::GatewayWorkflowToolProvider<
    crate::tools::context::AgentContextHost,
>;
#[cfg(test)]
use gateway_workflow::tool_provider::{workflow_request_root, workflow_tool_call_error_text};
fn workflow_tool_runtime_context(request: &WorkflowRunRequest) -> ToolRuntimeContext {
    gateway_workflow::tool_provider::workflow_tool_runtime_context::<
        crate::tools::context::AgentContextHost,
    >(request)
}

#[cfg(test)]
#[path = "../../../../../libs/gateway-workflow/src/server.rs"]
mod server_test_source;
#[cfg(test)]
#[path = "../../../../../libs/gateway-workflow/src/host_tests.rs"]
mod workflow_tests;
