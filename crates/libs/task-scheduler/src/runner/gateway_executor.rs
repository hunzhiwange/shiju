use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::thread;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::Value;
use vw_api_chat::chat::GatewayChatStreamRequest;
use vw_api_transport::{TenantScope, common::TimestampMs};
use vw_api_task::{TaskPoolWorktreeRecycleResponse, TaskPoolWorktreeReleaseResponse};

use crate::domain::AgentSchedulerContext;
use crate::runner::local::{
    LocalAgentExecutionOutput, LocalAgentExecutionRequest, LocalAgentExecutor, LocalAgentWorkspace,
    LocalAgentWorkspaceRecycleRequest, LocalAgentWorkspaceReleaseRequest,
    LocalAgentWorkspaceRequest,
};
use crate::store::AgentSchedulerStore;
use session_port::chat_stream::{
    GatewayChatStreamCollected, SCHEDULER_LLM_TIMING_FIELD, SchedulerLlmTiming,
};
use agent_project as project;
pub use task_worktree_pool::TaskWorktreePoolService;

pub type GatewayFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;
pub type GatewayPayloadObserver<'a> = Box<dyn FnMut(&Value) + Send + 'a>;

pub trait GatewayWorktreePoolClient: Send + Sync {
    fn release_task_desk<'a>(
        &'a self,
        project: &'a project::Info,
        task_id: &'a vw_api_transport::TaskId,
    ) -> GatewayFuture<'a, TaskPoolWorktreeReleaseResponse>;

    fn recycle_task_desk<'a>(
        &'a self,
        project: &'a project::Info,
        task_id: &'a vw_api_transport::TaskId,
        taint_reason: Option<String>,
    ) -> GatewayFuture<'a, TaskPoolWorktreeRecycleResponse>;
}

struct RealGatewayWorktreePoolClient<H>(std::marker::PhantomData<H>);
impl<H: GatewayExecutorHost> GatewayWorktreePoolClient for RealGatewayWorktreePoolClient<H> {
    fn release_task_desk<'a>(
        &'a self,
        project: &'a project::Info,
        task_id: &'a vw_api_transport::TaskId,
    ) -> GatewayFuture<'a, TaskPoolWorktreeReleaseResponse> {
        Box::pin(async move { H::worktree_pool().release_task_desk(project, task_id).await })
    }

    fn recycle_task_desk<'a>(
        &'a self,
        project: &'a project::Info,
        task_id: &'a vw_api_transport::TaskId,
        taint_reason: Option<String>,
    ) -> GatewayFuture<'a, TaskPoolWorktreeRecycleResponse> {
        Box::pin(async move {
            H::worktree_pool().recycle_task_desk(project, task_id, taint_reason).await
        })
    }
}

pub trait GatewayChatStreamClient: std::fmt::Debug + Send + Sync {
    fn collect_with_observer<'a>(
        &'a self,
        workspace_path: String,
        body: GatewayChatStreamRequest,
        cancellation: tokio_util::sync::CancellationToken,
        observe_payload: GatewayPayloadObserver<'a>,
    ) -> GatewayFuture<'a, GatewayChatStreamCollected>;

    fn collect_scoped<'a>(
        &'a self,
        _tenant: TenantScope,
        workspace_path: String,
        body: GatewayChatStreamRequest,
        cancellation: tokio_util::sync::CancellationToken,
        observe_payload: GatewayPayloadObserver<'a>,
    ) -> GatewayFuture<'a, GatewayChatStreamCollected> {
        self.collect_with_observer(workspace_path, body, cancellation, observe_payload)
    }

    fn collect_plan_turn_scoped<'a>(
        &'a self,
        tenant: TenantScope,
        workspace_path: String,
        body: GatewayChatStreamRequest,
        cancellation: tokio_util::sync::CancellationToken,
        observe_payload: GatewayPayloadObserver<'a>,
    ) -> GatewayFuture<'a, GatewayChatStreamCollected> {
        self.collect_scoped(tenant, workspace_path, body, cancellation, observe_payload)
    }
}

#[derive(Debug, Clone)]
pub struct GatewayLocalAgentExecutor<H: GatewayExecutorHost> {
    host: std::marker::PhantomData<H>,
    store: AgentSchedulerStore,
    chat_stream: Arc<dyn GatewayChatStreamClient>,
}

impl<H: GatewayExecutorHost> GatewayLocalAgentExecutor<H> {
    pub fn new(store: AgentSchedulerStore) -> Self {
        Self { store, chat_stream: H::chat_stream(), host: std::marker::PhantomData }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn new_with_chat_stream(
        store: AgentSchedulerStore,
        chat_stream: Arc<dyn GatewayChatStreamClient>,
    ) -> Self {
        Self { store, chat_stream, host: std::marker::PhantomData }
    }
}

impl<H: GatewayExecutorHost> Default for GatewayLocalAgentExecutor<H> {
    fn default() -> Self {
        Self::new(AgentSchedulerStore::new())
    }
}

impl<H: GatewayExecutorHost> LocalAgentExecutor for GatewayLocalAgentExecutor<H> {
    fn lease_workspace(&self, request: LocalAgentWorkspaceRequest) -> Result<LocalAgentWorkspace> {
        lease_gateway_local_agent_workspace::<H>(request)
    }

    fn execute(&self, request: LocalAgentExecutionRequest) -> Result<LocalAgentExecutionOutput> {
        let raw_output = collect_gateway_local_agent_output::<H>(
            &self.store,
            request,
            Arc::clone(&self.chat_stream),
        )?;
        Ok(LocalAgentExecutionOutput { raw_output })
    }

    fn release_workspace(&self, request: LocalAgentWorkspaceReleaseRequest) -> Result<()> {
        release_gateway_local_agent_workspace::<H>(request)
    }

    fn recycle_workspace(&self, request: LocalAgentWorkspaceRecycleRequest) -> Result<()> {
        recycle_gateway_local_agent_workspace::<H>(request)
    }
}

fn lease_gateway_local_agent_workspace<H: GatewayExecutorHost>(
    request: LocalAgentWorkspaceRequest,
) -> Result<LocalAgentWorkspace> {
    run_gateway_future("create agent scheduler gateway worktree lease runtime", async move {
        let project = project_for_local_workspace(&request.tenant, &request.project_path).await?;
        let task_id = vw_api_transport::TaskId(request.task_id.as_str().to_string());
        let run_id = request.run_id.as_str().to_string();
        let agent = request.agent.clone();
        let workspace = lease_gateway_local_agent_workspace_for_project(
            request,
            &project,
            &RealGatewayWorktreePoolClient::<H>(std::marker::PhantomData),
        )
        .await?;
        H::worktree_pool()
            .bind_run(&project, &task_id, &run_id, agent)
            .await?;
        Ok(workspace)
    })
}

pub async fn lease_gateway_local_agent_workspace_for_project(
    request: LocalAgentWorkspaceRequest,
    project: &project::Info,
    _pool: &impl GatewayWorktreePoolClient,
) -> Result<LocalAgentWorkspace> {
    let path = request.project_path.canonicalize().context("resolve execution directory")?;
    if !path.is_dir() {
        bail!("execution directory is not a directory: {}", path.display());
    }
    let authorized =
        std::iter::once(&project.worktree).chain(project.sandboxes.iter()).any(|registered| {
            Path::new(registered).canonicalize().is_ok_and(|registered| registered == path)
        });
    if !authorized {
        bail!("execution directory is outside registered project: {}", path.display());
    }
    Ok(LocalAgentWorkspace {
        slot_id: None,
        path: path.to_string_lossy().into_owned(),
        branch: None,
    })
}

fn release_gateway_local_agent_workspace<H: GatewayExecutorHost>(request: LocalAgentWorkspaceReleaseRequest) -> Result<()> {
    run_gateway_future("create agent scheduler gateway worktree release runtime", async move {
        let project = project_for_local_workspace(&request.tenant, &request.project_path).await?;
        H::worktree_pool()
            .finish_run(
                &project,
                &vw_api_transport::TaskId(request.task_id.as_str().to_string()),
                request.run_id.as_str(),
                None,
            )
            .await?;
        release_gateway_local_agent_workspace_for_project(
            request,
            &project,
            &RealGatewayWorktreePoolClient::<H>(std::marker::PhantomData),
        )
        .await
    })
}

pub async fn release_gateway_local_agent_workspace_for_project(
    request: LocalAgentWorkspaceReleaseRequest,
    project: &project::Info,
    pool: &impl GatewayWorktreePoolClient,
) -> Result<()> {
    if request.workspace.slot_id.is_none() {
        return Ok(());
    }
    let task_id = vw_api_transport::TaskId(request.task_id.as_str().to_string());
    let response = pool
        .release_task_desk(project, &task_id)
        .await
        .context("release successful local agent worktree")?;
    if !response.released {
        bail!("task worktree pool did not release workspace for task {}", task_id.as_ref());
    }
    Ok(())
}

fn recycle_gateway_local_agent_workspace<H: GatewayExecutorHost>(request: LocalAgentWorkspaceRecycleRequest) -> Result<()> {
    run_gateway_future("create agent scheduler gateway worktree recycle runtime", async move {
        let project = project_for_local_workspace(&request.tenant, &request.project_path).await?;
        H::worktree_pool()
            .finish_run(
                &project,
                &vw_api_transport::TaskId(request.task_id.as_str().to_string()),
                request.run_id.as_str(),
                Some(request.taint_reason.clone()),
            )
            .await?;
        recycle_gateway_local_agent_workspace_for_project(
            request,
            &project,
            &RealGatewayWorktreePoolClient::<H>(std::marker::PhantomData),
        )
        .await
    })
}

pub async fn recycle_gateway_local_agent_workspace_for_project(
    request: LocalAgentWorkspaceRecycleRequest,
    project: &project::Info,
    pool: &impl GatewayWorktreePoolClient,
) -> Result<()> {
    if request.workspace.slot_id.is_none() {
        return Ok(());
    }
    let task_id = vw_api_transport::TaskId(request.task_id.as_str().to_string());
    let response = pool
        .recycle_task_desk(project, &task_id, Some(request.taint_reason))
        .await
        .context("recycle failed local agent worktree")?;
    if !response.recycled {
        bail!("task worktree pool did not recycle workspace for task {}", task_id.as_ref());
    }
    Ok(())
}

pub async fn project_for_local_workspace(tenant: &TenantScope, project_path: &Path) -> Result<project::Info> {
    let target = normalize_project_path(project_path);
    let projects = project::accessible_projects(tenant).await.context("list accessible projects")?;
    projects
        .into_iter()
        .find(|info| {
            normalize_project_path(Path::new(&info.worktree)) == target
                || info
                    .sandboxes
                    .iter()
                    .any(|sandbox| normalize_project_path(Path::new(sandbox)) == target)
        })
        .with_context(|| {
            format!(
                "registered project not found for local agent workspace: {}",
                project_path.display()
            )
        })
}

pub fn normalize_project_path(path: &Path) -> String {
    let value = path.to_string_lossy();
    let normalized = value.replace('\\', "/");
    normalized
        .trim_end_matches('/')
        .trim_start_matches('/')
        .strip_prefix("./")
        .unwrap_or_else(|| normalized.trim_end_matches('/').trim_start_matches('/'))
        .to_string()
}

fn collect_gateway_local_agent_output<H: GatewayExecutorHost>(
    store: &AgentSchedulerStore,
    request: LocalAgentExecutionRequest,
    chat_stream: Arc<dyn GatewayChatStreamClient>,
) -> Result<String> {
    let workflow_enabled = request.workflow_execution.as_ref().is_some_and(|handoff| handoff.workflow_enabled);
    let workspace_path = request.workspace.path.clone();
    let project_path = request.scheduler_context.clone();
    let task_id = request.task_id.clone();
    let run_id = request.run_id.clone();
    let tenant = request.scheduler_context.scope().project_scope().tenant_scope().clone();
    let mut body = gateway_local_agent_stream_request(&request);
    let native_handoff = request.workflow_execution.as_ref()
        .and_then(|options| options.acp_native_selection.as_ref());
    if native_handoff.is_some() {
        let task = store.load_task(&project_path, &task_id)?.context("workflow task disappeared")?;
        anyhow::ensure!(
            task.metadata["task_board.active_run_id"].as_str() == Some(run_id.as_str())
                && request.agent.is_some(),
            "workflow run no longer owns this step",
        );
        if let Some(entry) = crate::task_board::workflow_step_execution(&task)? {
            anyhow::ensure!(
                matches!(entry.handoff, vw_api_task::TaskPoolWorkflowStepHandoffDto::Agent {
                    agent_id, execution, ..
                } if Some(&agent_id) == request.agent.as_ref() && execution == request.workflow_execution),
                "workflow execution changed before dispatch",
            );
        }
    }
    let backend = native_handoff.map(|selection| &selection.backend).or(request.acp_agent.as_ref());
    if let (Some(agent), Some(backend)) = (request.agent.as_ref(), backend)
        && (native_handoff.is_some() || store.load_task(&project_path, &task_id)?.is_some_and(|task| {
            task.metadata.get("task_board.entry_revision").is_some()
        }))
    {
        let (profile, backend) = (agent.clone(), backend.clone());
        let agent_tenant = tenant.clone();
        let matches_profile = run_gateway_future("validate workflow execution agent", async move {
            Ok(H::execution_agent_matches(&agent_tenant, &profile, Some(&backend)).await)
        })?;
        anyhow::ensure!(matches_profile, "workflow execution agent is unavailable or does not match the ACP backend");
        if let Some(options) = body.options.as_mut().and_then(serde_json::Value::as_object_mut) {
            options.insert("agent".into(), serde_json::json!(agent));
        }
        body.agent = Some(agent.clone());
    }
    let tool_context = H::tool_context(
        body.session_id.as_ref().expect("scheduler session").as_ref().to_string(),
        workspace_path.clone(),
        crate::runner::worktree_owner::SchedulerWorktreeOwner {
            claims: Default::default(), store: store.clone(), project_path: request.project_path.clone(),
            context: request.scheduler_context.clone(),
            agent_exists: |tenant, name| {
                let (tenant, name) = (tenant.clone(), name.to_owned());
                run_gateway_future("resolve workflow agent", async move { Ok(H::agent_exists(&tenant, &name).await) })
            },
            task_id: task_id.clone(), run_id: run_id.clone(),
        },
    );
    let worktree_owner = tool_context.run_worktree_owner().expect("run owner").clone();
    let stream_store = store.clone();
    let (collected, timing) = run_gateway_future(
        "create agent scheduler gateway local executor runtime",
        H::scope_execution(async move {
            let cancellation = tokio_util::sync::CancellationToken::new();
            let mut timing = None;
            let result = {
                let observe_payload: GatewayPayloadObserver<'_> = Box::new(|payload| {
                            if let Some(value) = payload.get(SCHEDULER_LLM_TIMING_FIELD) {
                                match serde_json::from_value::<SchedulerLlmTiming>(value.clone()) {
                                    Ok(value) => timing = Some(value),
                                    Err(error) => tracing::warn!(%error, "invalid scheduler LLM timing"),
                                }
                            }
                            if let Err(error) = append_gateway_stream_payload_task_log(
                                &stream_store,
                                &project_path,
                                &task_id,
                                &run_id,
                                current_timestamp_ms(),
                                payload,
                            ) {
                                tracing::warn!(
                                    error = %error,
                                    task_id = task_id.as_str(),
                                    run_id = run_id.as_str(),
                                    "failed to append agent scheduler gateway stream log"
                                );
                            }
                });
                let collect = if workflow_enabled {
                    H::collect_plan(
                        chat_stream.as_ref(), tenant, workspace_path, body,
                        cancellation.clone(), observe_payload,
                    )
                } else {
                    chat_stream.collect_scoped(
                        tenant, workspace_path, body, cancellation.clone(), observe_payload,
                    )
                };
                let mut collection = Box::pin(tool_context::context::scope_tool_use_context(
                    tool_context, collect,
                ));
                let mut poll = tokio::time::interval(std::time::Duration::from_millis(50));
                loop {
                    tokio::select! {
                        biased;
                        _ = poll.tick() => {
                            let running = stream_store.load_task(&project_path, &task_id)
                                .ok().flatten().is_some_and(|task| {
                                    (task.status == crate::state_machine::AgentTaskStatus::Running
                                        && task.metadata["task_board.active_run_id"].as_str() == Some(run_id.as_str()))
                                        || crate::task_board::task_was_moved_by_run(&task, &run_id)
                                })
                                && stream_store.load_run(&project_path, &run_id)
                                    .ok().flatten().is_some_and(|run| {
                                        run.status == crate::domain::AgentRunStatus::Running
                                            && (!workflow_enabled || run.lease_expires_at_ms
                                                .is_none_or(|expires| expires > current_timestamp_ms()))
                                    });
                            if !running { cancellation.cancel(); }
                        }
                        result = &mut collection => break result,
                    }
                }
            };
            Ok((result, timing))
        }),
    )
    .unwrap_or_else(|error| (Err(error), None));
    if !collected.as_ref().err().is_some_and(|error| {
        error
            .downcast_ref::<crate::runner::local::ExecutionShutdownUnconfirmed>()
            .is_some()
    }) {
        if let Some(timing) = timing
            && let Err(error) = crate::task_board::AgentTaskBoardService::new(store)
                .record_run_work_log(
                    &request.scheduler_context,
                    &request.task_id,
                    &request.run_id,
                    &timing,
                    current_timestamp_ms(),
                )
        {
            tracing::error!(
                %error, task_id = request.task_id.as_str(), run_id = request.run_id.as_str(),
                "failed to save scheduler AI work log"
            );
        }
        worktree_owner.release_directories()?;
    } else {
        worktree_owner.retain_unconfirmed()?;
    }
    Ok(collected?.output)
}

pub use super::gateway_request::*;

pub fn run_gateway_future<T, F>(context: &'static str, future: F) -> Result<T>
where
    T: Send + 'static,
    F: Future<Output = Result<T>> + Send + 'static,
{
    if tokio::runtime::Handle::try_current().is_ok() {
        return thread::spawn(move || block_on_gateway_future(context, future)).join().map_err(
            |_| {
                anyhow!(crate::runner::local::ExecutionShutdownUnconfirmed(
                    format!("{context} thread panicked")
                ))
            },
        )?;
    }
    block_on_gateway_future(context, future)
}

fn block_on_gateway_future<T, F>(context: &'static str, future: F) -> Result<T>
where
    F: Future<Output = Result<T>>,
{
    let runtime =
        tokio::runtime::Builder::new_current_thread().enable_all().build().context(context)?;
    runtime.block_on(future)
}

fn current_timestamp_ms() -> TimestampMs {
    TimestampMs(chrono::Utc::now().timestamp_millis().max(0))
}


pub trait GatewayExecutorHost: Clone + std::fmt::Debug + Send + Sync + 'static {
    type ContextHost: tool_context::host::ContextHost;

    fn automatic_dispatch_enabled(_tenant: &TenantScope) -> impl Future<Output = Result<bool>> + Send {
        async { Ok(true) }
    }

    fn scope_execution<F: Future + Send>(future: F) -> impl Future<Output = F::Output> + Send {
        future
    }

    fn scope_blocking_execution<F, T>(action: F) -> impl FnOnce() -> T + Send
    where
        F: FnOnce() -> T + Send,
    {
        action
    }

    fn agent_exists(tenant: &TenantScope, name: &str) -> impl Future<Output = bool> + Send;
    fn execution_agent_matches(tenant: &TenantScope, name: &str, backend: Option<&str>) -> impl Future<Output = bool> + Send;
    fn load_execution_agent_identities(
        _context: &AgentSchedulerContext,
        session_ids: Vec<String>,
    ) -> impl Future<Output = Result<Vec<Option<vw_api_chat_identity::SessionAgentIdentity>>>> + Send {
        async move { Ok(vec![None; session_ids.len()]) }
    }

    fn worktree_pool() -> &'static task_worktree_pool::TaskWorktreePoolService;
    fn resolve_task_reply_execution(
        _context: &AgentSchedulerContext,
        _agent: &str,
        _options: vw_api_agent_scheduler::AgentSchedulerTaskReplyOptions,
    ) -> impl Future<Output = Result<crate::task_board::detail::TaskReplyExecution>> + Send {
        async { bail!("task reply target is unavailable") }
    }
    fn chat_stream() -> Arc<dyn GatewayChatStreamClient>;
    fn collect_plan<'a>(
        _chat: &'a dyn GatewayChatStreamClient,
        _tenant: TenantScope,
        _workspace_path: String,
        _body: GatewayChatStreamRequest,
        _cancellation: tokio_util::sync::CancellationToken,
        _observe_payload: GatewayPayloadObserver<'a>,
    ) -> GatewayFuture<'a, GatewayChatStreamCollected> {
        Box::pin(async { bail!("scheduler host does not support plan execution") })
    }
    fn tool_context(session_id: String, workspace_path: String,
        owner: super::worktree_owner::SchedulerWorktreeOwner)
        -> Arc<tool_context::context::ToolUseContext<Self::ContextHost>>;
}
