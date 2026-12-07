//! 真实网关I/O与工具上下文组合，执行编排归task-scheduler。
#[cfg(test)]
use crate::agent_scheduler::runner::local::*;
#[cfg(test)]
use crate::agent_scheduler::store::AgentSchedulerStore;
use anyhow::anyhow;
#[cfg(test)]
use anyhow::bail;
use session_port::chat_stream::GatewayChatStreamCollected;
use std::sync::Arc;
#[cfg(test)]
use task_scheduler::runner::gateway_executor::run_gateway_future;
use task_scheduler::runner::gateway_executor::{
    GatewayChatStreamClient, GatewayFuture, GatewayPayloadObserver,
};
#[cfg(test)]
use task_scheduler::runner::gateway_request::*;
use vw_api_chat::chat::GatewayChatStreamRequest;
use vw_api_transport::TenantScope;
#[derive(Debug, Clone)]
pub(crate) struct SchedulerGatewayHost;
impl task_scheduler::runner::gateway_executor::GatewayExecutorHost for SchedulerGatewayHost {
    type ContextHost = crate::tools::context::AgentContextHost;
    async fn agent_exists(tenant: &TenantScope, name: &str) -> bool {
        crate::session::ui_store::with_tenant_scope(tenant.clone(), crate::agent::get(name))
            .await
            .is_some()
    }
    async fn execution_agent_matches(
        tenant: &TenantScope,
        name: &str,
        backend: Option<&str>,
    ) -> bool {
        let Some(profile) =
            crate::session::ui_store::with_tenant_scope(tenant.clone(), crate::agent::get(name))
                .await
        else {
            return false;
        };
        match profile.runtime {
            config_agent::AgentRuntime::Native => backend.is_none(),
            config_agent::AgentRuntime::Acp { backend: configured } => {
                backend == Some(configured.as_str())
                    && configured != acp_agent_registry::EMPLOYEE_ACP_BACKEND
            }
        }
    }
    fn worktree_pool() -> &'static task_scheduler::runner::gateway_executor::TaskWorktreePoolService
    {
        gateway_task::task_pool::task_worktree_pool_service()
    }
    fn chat_stream() -> Arc<dyn GatewayChatStreamClient> {
        Arc::new(RealGatewayChatStreamClient)
    }
    fn collect_plan<'a>(
        chat: &'a dyn GatewayChatStreamClient,
        tenant: TenantScope,
        workspace_path: String,
        body: GatewayChatStreamRequest,
        cancellation: tokio_util::sync::CancellationToken,
        observe_payload: GatewayPayloadObserver<'a>,
    ) -> GatewayFuture<'a, GatewayChatStreamCollected> {
        Box::pin(crate::session::ui_store::with_tenant_scope(
            tenant.clone(),
            crate::task_plan_run::collect_scheduled_plan(
                chat,
                tenant,
                workspace_path,
                body,
                cancellation,
                observe_payload,
            ),
        ))
    }

    fn tool_context(
        session_id: String,
        workspace_path: String,
        owner: task_scheduler::runner::worktree_owner::SchedulerWorktreeOwner,
    ) -> Arc<crate::tools::ToolUseContext> {
        let tenant = owner.context.scope().project_scope().tenant_scope().clone();
        crate::session::ui_store::with_tenant_scope_sync(tenant, || {
            Arc::new(
                crate::tools::ToolUseContext::new(session_id, Some(workspace_path))
                    .with_run_worktree_owner(crate::tools::RunWorktreeOwner::new(owner)),
            )
        })
    }
}
pub(crate) type GatewayLocalAgentExecutor =
    task_scheduler::runner::gateway_executor::GatewayLocalAgentExecutor<SchedulerGatewayHost>;
#[derive(Debug)]
struct RealGatewayChatStreamClient;

impl GatewayChatStreamClient for RealGatewayChatStreamClient {
    #[cfg(not(test))]
    fn collect_with_observer<'a>(
        &'a self,
        workspace_path: String,
        body: GatewayChatStreamRequest,
        cancellation: tokio_util::sync::CancellationToken,
        observe_payload: GatewayPayloadObserver<'a>,
    ) -> GatewayFuture<'a, GatewayChatStreamCollected> {
        Box::pin(collect_gateway_turn(workspace_path, body, cancellation, false, observe_payload))
    }

    #[cfg(test)]
    fn collect_with_observer<'a>(
        &'a self,
        _workspace_path: String,
        _body: GatewayChatStreamRequest,
        _cancellation: tokio_util::sync::CancellationToken,
        _observe_payload: GatewayPayloadObserver<'a>,
    ) -> GatewayFuture<'a, GatewayChatStreamCollected> {
        Box::pin(async { bail!("real gateway chat stream client is disabled in tests") })
    }

    fn collect_scoped<'a>(
        &'a self,
        tenant: TenantScope,
        workspace_path: String,
        body: GatewayChatStreamRequest,
        cancellation: tokio_util::sync::CancellationToken,
        observe_payload: GatewayPayloadObserver<'a>,
    ) -> GatewayFuture<'a, GatewayChatStreamCollected> {
        Box::pin(crate::session::ui_store::with_tenant_scope(
            tenant,
            self.collect_with_observer(workspace_path, body, cancellation, observe_payload),
        ))
    }

    fn collect_plan_turn_scoped<'a>(
        &'a self,
        tenant: TenantScope,
        workspace_path: String,
        body: GatewayChatStreamRequest,
        cancellation: tokio_util::sync::CancellationToken,
        observe_payload: GatewayPayloadObserver<'a>,
    ) -> GatewayFuture<'a, GatewayChatStreamCollected> {
        Box::pin(crate::session::ui_store::with_tenant_scope(
            tenant,
            collect_gateway_turn(workspace_path, body, cancellation, true, observe_payload),
        ))
    }
}

async fn collect_gateway_turn(
    workspace_path: String,
    body: GatewayChatStreamRequest,
    cancellation: tokio_util::sync::CancellationToken,
    plan_turn: bool,
    mut observe_payload: GatewayPayloadObserver<'_>,
) -> anyhow::Result<GatewayChatStreamCollected> {
    use crate::gateway::api::handlers::session::stream::{
        Host, collect_scheduler_gateway_chat_stream,
    };
    let sanitize = agent_util::credentials::scrub_credentials;
    let observe = |payload: &serde_json::Value| {
        if let Some(error) = payload.get("error").and_then(serde_json::Value::as_str) {
            let mut safe = payload.clone();
            safe["error"] = serde_json::Value::String(sanitize(error));
            observe_payload(&safe);
        } else {
            observe_payload(payload);
        }
    };
    let result = if plan_turn {
        gateway_session::stream::collect_scheduler_plan_turn::<Host>(
            workspace_path,
            body,
            cancellation,
            observe,
        )
        .await
    } else {
        collect_scheduler_gateway_chat_stream(workspace_path, body, cancellation, observe).await
    };
    result.map_err(|error| {
        let message = sanitize(&error.to_string());
        if message.contains("execution shutdown unconfirmed") {
            anyhow!(crate::agent_scheduler::runner::local::ExecutionShutdownUnconfirmed(message))
        } else {
            anyhow!(message)
        }
    })
}

#[cfg(test)]
#[path = "gateway_executor_tests.rs"]
mod gateway_executor_tests;
