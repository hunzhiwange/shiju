#[cfg(test)]
use crate::agent_scheduler::runner::local::*;
#[cfg(test)]
use crate::agent_scheduler::store::AgentSchedulerStore;
use crate::provider::connections::chatgpt;
use anyhow::anyhow;
#[cfg(test)]
use anyhow::bail;
use session_port::chat_stream::GatewayChatStreamCollected;
use std::future::Future;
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

    async fn automatic_dispatch_enabled(tenant: &TenantScope) -> anyhow::Result<bool> {
        Ok(crate::config::get_global_for_tenant_without_env(tenant).await?.scheduler.enabled)
    }

    fn scope_execution<F: Future + Send>(future: F) -> impl Future<Output = F::Output> + Send {
        chatgpt::with_local(chatgpt::local(), future)
    }

    fn scope_blocking_execution<F, T>(action: F) -> impl FnOnce() -> T + Send
    where
        F: FnOnce() -> T + Send,
    {
        let local = chatgpt::local();
        move || chatgpt::with_local_sync(local, action)
    }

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

    async fn load_execution_agent_identities(
        context: &task_scheduler::domain::AgentSchedulerContext,
        session_ids: Vec<String>,
    ) -> anyhow::Result<Vec<Option<vw_api_chat_identity::SessionAgentIdentity>>> {
        let home = crate::global::paths().home.clone();
        let scope = context.scope().project_scope().clone();
        agent_database::run_isolated(move || {
            session_engine::binding_store::load_scoped_agent_identities(
                &home,
                scope.tenant_scope(),
                scope.project_id().as_ref(),
                session_ids.iter().map(String::as_str),
            )
        })
        .await?
    }

    async fn resolve_task_reply_execution(
        context: &task_scheduler::domain::AgentSchedulerContext,
        agent: &str,
        options: vw_api_agent_scheduler::AgentSchedulerTaskReplyOptions,
    ) -> anyhow::Result<task_scheduler::task_board::detail::TaskReplyExecution> {
        use crate::gateway::api::handlers::session::stream::Host;
        use gateway_session::message_host::MessageHost;

        let scope = context.scope().project_scope().clone();
        let cwd = context
            .project_path()
            .to_str()
            .ok_or_else(|| anyhow!("invalid project directory"))?
            .to_owned();
        let agent = agent.to_owned();
        Host::with_tenant_instance(scope.tenant_scope().clone(), cwd.clone(), move || {
            Box::pin(async move {
                if crate::project::instance::project()
                    .is_none_or(|project| project.id != scope.project_id().as_ref())
                {
                    return Err(gateway_types::ApiError::not_found("project not found"));
                }
                resolve_reply_options(&cwd, &agent, options).await.map_err(|_| {
                    gateway_types::ApiError::bad_request(
                        "agent or reply execution selection is unavailable",
                    )
                })
            })
        })
        .await
        .map_err(|_| anyhow!("agent or reply execution selection is unavailable"))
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
    } else if let Some(session) = body
        .session_id
        .as_ref()
        .filter(|id| id.as_ref().starts_with(vw_api_chat::chat::TASK_REPLY_SESSION_PREFIX))
    {
        let context = crate::tools::ToolUseContext::new(
            session.as_ref().to_owned(),
            Some(workspace_path.clone()),
        )
        .as_task_reply();
        tool_context::context::scope_tool_use_context(
            Arc::new(context),
            collect_scheduler_gateway_chat_stream(workspace_path, body, cancellation, observe),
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

async fn resolve_reply_options(
    cwd: &str,
    agent: &str,
    mut options: vw_api_agent_scheduler::AgentSchedulerTaskReplyOptions,
) -> anyhow::Result<task_scheduler::task_board::detail::TaskReplyExecution> {
    use crate::gateway::api::handlers::session::stream::Host;
    use gateway_session::stream_host::StreamHost;
    use task_scheduler::task_board::detail::TaskReplyExecution;
    use vw_api_acp_model::acp_model_source::AcpModelSource;
    use vw_api_agent_scheduler::TASK_REPLY_PROFILE_PREFIX;

    let direct_backend = agent.strip_prefix(TASK_REPLY_PROFILE_PREFIX).is_none();
    let selected = agent
        .strip_prefix(TASK_REPLY_PROFILE_PREFIX)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("acp-{agent}"));
    let (binding, config) = Host::prepare_binding(
        "",
        Some(&selected),
        options.model.as_deref(),
        std::path::Path::new(cwd),
        session_engine::admission::EmployeeAdmission::Unverified,
    )
    .await?;
    let backend = match &binding.runtime {
        config_agent::AgentRuntime::Native => {
            anyhow::ensure!(
                !direct_backend && options.acp_model_source != Some(AcpModelSource::CliLocal),
                "invalid native reply target or model source"
            );
            options.acp_model_source = None;
            None
        }
        config_agent::AgentRuntime::Acp { backend } => {
            anyhow::ensure!(!direct_backend || agent == backend, "ACP backend has changed");
            anyhow::ensure!(
                options.tool_ids.is_none()
                    && options.skill_ids.is_none()
                    && options.mcp_tool_ids.is_none(),
                "explicit resources are unavailable for ACP task replies"
            );
            let requested = options.acp_model_source.or_else(|| {
                (options.model.is_some()
                    || binding.force_model_selection
                    || matches!(binding.defaults.model, config_agent::AgentDefault::Fixed(_)))
                .then_some(AcpModelSource::SessionModel)
            });
            let source =
                Host::scheduler_acp_source(backend, requested).map_err(anyhow::Error::msg)?;
            anyhow::ensure!(
                source != AcpModelSource::CliLocal
                    || (options.model.is_none() && !binding.force_model_selection),
                "CLI-local reply conflicts with the selected model"
            );
            options.acp_model_source = Some(source);
            Some(backend.clone())
        }
    };
    if options.acp_model_source != Some(AcpModelSource::CliLocal) {
        let model = match (options.model.take(), &binding.defaults.model) {
            (Some(model), _) => model,
            (None, config_agent::AgentDefault::Fixed(model)) => {
                format!("{}/{}", model.provider, model.model)
            }
            (None, config_agent::AgentDefault::Inherit) => {
                let model =
                    crate::provider::provider::default_model().await.map_err(anyhow::Error::msg)?;
                format!("{}/{}", model.provider_id, model.model_id)
            }
        };
        let parsed = crate::provider::provider::parse_model(&model);
        let entry =
            crate::provider::provider::get_model(&parsed.provider_id, &parsed.model_id).await?;
        if let Some(effort) = options.reasoning_effort {
            let effort = serde_json::to_value(effort)?;
            anyhow::ensure!(
                entry.capabilities.reasoning
                    && model_reasoning::reasoning_levels(
                        &entry.api.id,
                        &entry.api.adapter,
                        &entry.provider_id,
                        &entry.api.url,
                        entry.capabilities.reasoning_options.as_deref(),
                    )
                    .iter()
                    .any(|level| effort.as_str() == Some(level.as_str())),
                "reasoning level is unavailable for this reply model"
            );
        }
        options.model = Some(model);
    }
    if let Some(skills) = &options.skill_ids {
        use session_engine::admission_host::AdmissionHost;
        let available = crate::session::agent_binding::AdmissionHost::skills(
            std::path::Path::new(cwd),
            &config,
        );
        anyhow::ensure!(
            skills.iter().all(|id| {
                available.iter().any(|(key, enabled)| *enabled && key.eq_ignore_ascii_case(id))
            }),
            "skill selection is outside the reply agent scope"
        );
    }
    Ok(TaskReplyExecution { backend, options })
}

#[cfg(test)]
#[path = "gateway_executor_tests.rs"]
mod gateway_executor_tests;

#[cfg(test)]
pub(crate) use gateway_executor_tests::FixtureGatewayClient;
