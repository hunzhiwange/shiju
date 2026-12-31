use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use serde_json::{Map, Value, json};
use tokio::sync::Mutex as AsyncMutex;
#[cfg(all(not(test), not(target_arch = "wasm32")))]
use vw_api_agent_scheduler::{
    AgentEventDto, AgentEventKindDto, AgentOutboxMessageDto, AgentOutboxMessageStatusDto,
    AgentSchedulerBulkCommandRequest, AgentSchedulerBulkCommandResponse,
    AgentSchedulerCommandKindDto,
    AgentSchedulerCommandRequest as AgentSchedulerProjectCommandRequest,
    AgentSchedulerCommandResponse as AgentSchedulerProjectCommandResponse,
    AgentSchedulerCreateTaskRequest, AgentSchedulerCreateTaskResponse,
    AgentSchedulerLegacyImportRequest, AgentSchedulerLegacyImportResponse,
    AgentSchedulerOutboxDrainRequest as AgentSchedulerProjectOutboxDrainRequest,
    AgentSchedulerOutboxDrainResponse as AgentSchedulerProjectOutboxDrainResponse,
    AgentSchedulerReplaceTaskGraphRequest, AgentSchedulerTaskArtifactDto,
    AgentSchedulerTaskArtifactsResponse, AgentSchedulerTaskBoardEventDto,
    AgentSchedulerTaskBoardEventsResponse, AgentSchedulerTaskBoardSnapshotReadModelDto,
    AgentSchedulerTaskBoardStatusResponse, AgentSchedulerTaskBoardTaskDto,
    AgentSchedulerTaskBoardTaskReadModelDto, AgentSchedulerTaskBoardWorkflowResponse,
    AgentSchedulerTaskGraphEdgeDto, AgentSchedulerTaskGraphReadinessDto,
    AgentSchedulerTaskGraphResponse, AgentSchedulerTaskGraphTaskDto, AgentSchedulerTaskLogDto,
    AgentSchedulerTaskLogsResponse, AgentSchedulerTaskMetadataUpdateRequest,
    AgentSchedulerTaskMetadataUpdateResponse,
    AgentSchedulerWakeRequest as AgentSchedulerProjectWakeRequest,
    AgentSchedulerWakeResponse as AgentSchedulerProjectWakeResponse,
    AgentSchedulerWorkspaceContextDto, AgentTaskDto, AgentTaskKindDto, AgentTaskStatusDto,
    TaskDependencyNodeDto,
};
#[cfg(any(test, target_arch = "wasm32"))]
use vw_api_agent_scheduler::{
    AgentEventDto, AgentEventKindDto, AgentOutboxMessageDto, AgentOutboxMessageStatusDto,
    AgentSchedulerBulkCommandRequest, AgentSchedulerBulkCommandResponse,
    AgentSchedulerCommandKindDto,
    AgentSchedulerCommandRequest as AgentSchedulerProjectCommandRequest,
    AgentSchedulerCommandResponse as AgentSchedulerProjectCommandResponse,
    AgentSchedulerCreateTaskRequest, AgentSchedulerCreateTaskResponse,
    AgentSchedulerLegacyImportRequest, AgentSchedulerLegacyImportResponse,
    AgentSchedulerOutboxDrainRequest as AgentSchedulerProjectOutboxDrainRequest,
    AgentSchedulerOutboxDrainResponse as AgentSchedulerProjectOutboxDrainResponse,
    AgentSchedulerReplaceTaskGraphRequest, AgentSchedulerTaskArtifactDto,
    AgentSchedulerTaskArtifactsResponse, AgentSchedulerTaskBoardEventDto,
    AgentSchedulerTaskBoardEventsResponse, AgentSchedulerTaskBoardSnapshotReadModelDto,
    AgentSchedulerTaskBoardStatusResponse, AgentSchedulerTaskBoardTaskDto,
    AgentSchedulerTaskBoardTaskReadModelDto, AgentSchedulerTaskBoardWorkflowResponse,
    AgentSchedulerTaskGraphEdgeDto, AgentSchedulerTaskGraphReadinessDto,
    AgentSchedulerTaskGraphResponse, AgentSchedulerTaskGraphTaskDto, AgentSchedulerTaskLogDto,
    AgentSchedulerTaskLogsResponse, AgentSchedulerTaskMetadataUpdateRequest,
    AgentSchedulerTaskMetadataUpdateResponse,
    AgentSchedulerWakeRequest as AgentSchedulerProjectWakeRequest,
    AgentSchedulerWakeResponse as AgentSchedulerProjectWakeResponse,
    AgentSchedulerWorkspaceContextDto, AgentTaskDto, AgentTaskKindDto, AgentTaskStatusDto,
    TaskDependencyNodeDto,
};
use vw_api_agent_scheduler::{
    AgentSchedulerDispatchBlockerDto, AgentSchedulerDispatchedRunDto,
    AgentSchedulerSelectWorkflowRequest, AgentSchedulerTaskLabelDto,
    AgentSchedulerTaskLabelMutation, AgentSchedulerTaskModuleDto, AgentSchedulerTaskModuleMutation,
    AgentSchedulerTaskPropertyDto, AgentSchedulerTaskPropertyMutation,
    AgentSchedulerTaskPropertyOption, AgentSchedulerTaskReleaseCatalog,
    AgentSchedulerTaskReleaseMutation, TASK_LABEL_IDS_METADATA_KEY, TASK_MODULE_IDS_METADATA_KEY,
    TASK_PROPERTY_VALUES_METADATA_KEY, TASK_RELEASE_IDS_METADATA_KEY,
};
use vw_api_task::TaskPoolWorkflowStatusCategoryDto;
use vw_api_transport::common::TimestampMs;

use gateway_types::ApiError;
use task_scheduler::adapters::dispatch::LocalOnlyDispatchAdapter;
use task_scheduler::domain::{
    AgentRunStatus, AgentSchedulerContext, AssigneeId, RunId, TaskId, TeamId,
};
use task_scheduler::engine::dispatch::{
    DispatchBlocker, DispatchReadinessSnapshot, load_dispatch_workflow, ready_queued_finite_task,
    task_lifecycle_allows_dispatch,
};
use task_scheduler::engine::recovery::{RecoveryEngine, RecoveryOutcome};
use task_scheduler::events::AgentEventKind;
use task_scheduler::outbox_dispatcher::OutboxDispatcher;
use task_scheduler::policy::{
    AgentSchedulerPolicyConfig, AgentSchedulerPolicyOutcome, AgentSchedulerPolicyService,
};
use task_scheduler::runner::gateway_executor::{GatewayExecutorHost, GatewayLocalAgentExecutor};
use task_scheduler::runner::local::{
    LocalAgentExecutor, LocalAgentRunner, LocalAgentRunnerOutcome, LocalAgentRunnerRequest,
};
use task_scheduler::state_machine::{AgentTaskKind, AgentTaskStatus};
use task_scheduler::store::artifacts::StoredTaskArtifact;
use task_scheduler::store::events::{AppendAgentEventRequest, StoredAgentEvent};
use task_scheduler::store::logs::{
    AppendAgentTaskLogRequest, StoredAgentRunWorkspaceContext, StoredAgentTaskLog,
};
use task_scheduler::store::outbox::{OutboxMessageStatus, StoredOutboxMessage};
use task_scheduler::store::runs::StoredAgentRun;
use task_scheduler::store::tasks::{
    AgentTaskBoardUpdate, AgentTaskDagNode, AgentTaskFilter, NewAgentTask, StoredAgentTask,
};
use task_scheduler::store::{
    AgentSchedulerStorageContext, AgentSchedulerStore, AutomaticTaskCandidate,
};
use task_scheduler::task_board::AgentTaskBoardService;
use task_scheduler::task_graph::{
    AgentTaskDependency, TaskGraph, TaskGraphReadiness, TaskGraphTaskSnapshot,
};

use crate::*;
const DEFAULT_EVENT_LIMIT: usize = 100;
const MAX_EVENT_LIMIT: usize = 1_000;
const DEFAULT_OUTBOX_DRAIN_LIMIT: usize = 50;
const MAX_OUTBOX_DRAIN_LIMIT: usize = 500;
const AUTOMATIC_DISPATCH_IDLE_MAX_WAIT: Duration = Duration::from_secs(60);
const AUTOMATIC_DISPATCH_MIN_WAIT: Duration = Duration::from_millis(100);
const AUTOMATIC_DISPATCH_RETRY_WAIT: Duration = Duration::from_secs(5);

type ProjectDispatchLock = Arc<AsyncMutex<()>>;

pub(crate) const DEFAULT_PROJECT_WAKE_MAX_CONCURRENT: usize = 3;
pub(crate) const MAX_PROJECT_WAKE_MAX_CONCURRENT: usize = 10;

#[derive(Clone, Default)]
struct ProjectDispatchLocks {
    locks: Arc<Mutex<HashMap<PathBuf, ProjectDispatchLock>>>,
}

impl ProjectDispatchLocks {
    fn lock_for(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
    ) -> ProjectDispatchLock {
        let mut locks = self.locks.lock().unwrap_or_else(|poison| poison.into_inner());
        Arc::clone(
            locks
                .entry(project_path.storage_project_path().to_path_buf())
                .or_insert_with(|| Arc::new(AsyncMutex::new(()))),
        )
    }
}

#[derive(Clone)]
pub struct StoreBackedAgentSchedulerGateway<H: GatewayExecutorHost> {
    host: std::marker::PhantomData<H>,
    pub store: AgentSchedulerStore,
    executor: Arc<dyn LocalAgentExecutor + Send + Sync>,
    dispatch_locks: ProjectDispatchLocks,
    reply_queues: task_replies::ReplyQueues,
    background_runtime: Option<tokio::runtime::Handle>,
    dispatch_notify: Arc<tokio::sync::Notify>,
    next_due_hint_ms: Arc<Mutex<Option<i64>>>,
}

impl<H: GatewayExecutorHost> Default for StoreBackedAgentSchedulerGateway<H> {
    fn default() -> Self {
        let store = AgentSchedulerStore::new();
        Self {
            host: std::marker::PhantomData,
            executor: Arc::new(GatewayLocalAgentExecutor::<H>::new(store.clone())),
            dispatch_locks: ProjectDispatchLocks::default(),
            reply_queues: Default::default(),
            background_runtime: None,
            dispatch_notify: Arc::new(tokio::sync::Notify::new()),
            next_due_hint_ms: Arc::new(Mutex::new(None)),
            store,
        }
    }
}

impl<H: GatewayExecutorHost> StoreBackedAgentSchedulerGateway<H> {
    pub fn with_background_runtime(mut self, runtime: tokio::runtime::Handle) -> Self {
        self.background_runtime = Some(runtime);
        self
    }

    fn background_runtime(&self) -> tokio::runtime::Handle {
        self.background_runtime.clone().unwrap_or_else(tokio::runtime::Handle::current)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn with_executor<E>(executor: E) -> Self
    where
        E: LocalAgentExecutor + Send + Sync + 'static,
    {
        Self {
            host: std::marker::PhantomData,
            store: AgentSchedulerStore::new(),
            executor: Arc::new(executor),
            dispatch_locks: ProjectDispatchLocks::default(),
            reply_queues: Default::default(),
            background_runtime: None,
            dispatch_notify: Arc::new(tokio::sync::Notify::new()),
            next_due_hint_ms: Arc::new(Mutex::new(None)),
        }
    }

    pub fn notify_dispatch(&self) {
        self.dispatch_notify.notify_one();
    }

    pub(crate) fn note_scheduled_due_timestamp(&self, timestamp: Option<&str>) {
        let Some(due_ms) = timestamp.and_then(parse_rfc3339_utc_ms) else {
            return;
        };
        let mut guard = self.next_due_hint_ms.lock().unwrap_or_else(|poison| poison.into_inner());
        let replace = guard.is_none_or(|existing| due_ms < existing);
        if replace {
            *guard = Some(due_ms);
        }
        drop(guard);
        self.notify_dispatch();
    }

    pub(crate) fn next_automatic_dispatch_wait(&self, now_ms: i64, had_error: bool) -> Duration {
        compute_automatic_dispatch_wait(&self.next_due_hint_ms, now_ms, had_error)
    }

    async fn validate_step_handoff(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        key: &str,
        workflow: &vw_api_task::TaskPoolWorkflowSnapshotDto,
    ) -> Result<(), ApiError> {
        use vw_api_task::TaskPoolWorkflowStepHandoffDto;
        let bridge = task_scheduler::lifecycle_bridge::LifecycleBridge::new(workflow);
        bridge.status(key).map_err(map_bad_request)?;
        let handoff = &bridge.step(key).map_err(map_bad_request)?.handoff;
        let scope = context.storage_scope().map_err(map_scheduler_error)?;
        let tenant = scope.project_scope().tenant_scope();
        match handoff {
            TaskPoolWorkflowStepHandoffDto::KeepAssignee => Ok(()),
            TaskPoolWorkflowStepHandoffDto::Member { member_id } => {
                if member_id != scope.project_scope().user_id().as_ref() {
                    return Err(ApiError::bad_request(
                        "member handoff must target the current ShiJu login user",
                    ));
                }
                Ok(())
            }
            TaskPoolWorkflowStepHandoffDto::Agent { agent_id, execution, .. } => {
                if let Some(options) = execution {
                    options.validate().map_err(ApiError::bad_request)?;
                    if let Some(selection) = &options.acp_native_selection
                        && !H::execution_agent_matches(tenant, agent_id, Some(&selection.backend))
                            .await
                    {
                        return Err(ApiError::bad_request("workflow ACP backend has changed"));
                    }
                }
                if !H::agent_exists(tenant, agent_id).await {
                    return Err(ApiError::bad_request(format!("unknown agent: {agent_id}")));
                }
                Ok(())
            }
        }
    }

    async fn validate_task_step_entry(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        key: &str,
        workflow: &vw_api_task::TaskPoolWorkflowSnapshotDto,
        expected_parent: Option<&TaskId>,
    ) -> Result<(), ApiError> {
        let task = self
            .store
            .load_task(context, task_id)
            .map_err(map_scheduler_error)?
            .ok_or_else(|| ApiError::not_found("task not found"))?;
        if let Some(parent) = expected_parent
            && task_scheduler::task_board::detail::parent_task_id(&task.metadata)
                != Some(parent.as_str())
        {
            return Err(ApiError::bad_request(
                "task is no longer an editable child of this parent",
            ));
        }
        let key = key.trim();
        if task_scheduler::task_board::task_board_status_key(&task) == key {
            return Ok(());
        }
        self.validate_step_handoff(context, key, workflow).await
    }

    fn wake_after_handoff(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
    ) -> Result<(), ApiError> {
        self.notify_dispatch();
        let context = owned_scheduler_context(context)?;
        let gateway = self.clone();
        self.background_runtime().spawn(H::scope_execution(async move {
            if let Err(error) = gateway
                .fill_project_slots(
                    &context,
                    current_timestamp_ms(),
                    DEFAULT_PROJECT_WAKE_MAX_CONCURRENT,
                )
                .await
            {
                tracing::warn!(%error, "scheduler step handoff wake failed");
            }
        }));
        Ok(())
    }

    fn project_dispatch_lock(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
    ) -> ProjectDispatchLock {
        self.dispatch_locks.lock_for(project_path)
    }
}

impl<H: GatewayExecutorHost> StoreBackedAgentSchedulerGateway<H> {
    pub async fn run_automatic_dispatch(&self) {
        loop {
            let had_error = match self.dispatch_waiting_tasks().await {
                Ok(()) => false,
                Err(error) => {
                    tracing::warn!(%error, "could not poll waiting tasks");
                    true
                }
            };
            let wait = self.next_automatic_dispatch_wait(current_timestamp_ms().0, had_error);
            let deadline = tokio::time::Instant::now() + wait;
            tokio::select! {
                () = self.dispatch_notify.notified() => {}
                () = tokio::time::sleep_until(deadline) => {}
            }
        }
    }

    async fn dispatch_waiting_tasks(&self) -> Result<()> {
        let store = self.store.clone();
        let candidates =
            tokio::task::spawn_blocking(move || store.automatic_task_candidates()).await??;
        let mut enabled_tenants = HashMap::new();
        for task in candidates {
            let tenant = task
                .context
                .scope()
                .project_scope()
                .tenant_scope()
                .clone()
                .with_user_id(Default::default());
            let enabled = match enabled_tenants.entry(tenant) {
                std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let enabled =
                        H::automatic_dispatch_enabled(entry.key()).await.unwrap_or_else(|error| {
                            tracing::warn!(%error, "could not read automatic dispatch setting");
                            false
                        });
                    *entry.insert(enabled)
                }
            };
            if !enabled {
                continue;
            }
            if let Err(error) = self.dispatch_waiting_task(&task).await {
                tracing::warn!(task_id = task.task_id.as_str(), %error, "could not dispatch waiting task");
            }
        }
        Ok(())
    }

    async fn dispatch_waiting_task(&self, task: &AutomaticTaskCandidate) -> Result<()> {
        let scope = task.context.scope().project_scope();
        if !agent_project::visible_project(scope).await?.is_some_and(|project| {
            task.context.project_path() == std::path::Path::new(&project.worktree)
        }) {
            return Ok(());
        }
        let lock = self.project_dispatch_lock(&task.context);
        let _guard = lock.lock().await;
        if !H::automatic_dispatch_enabled(scope.tenant_scope()).await? {
            return Ok(());
        }
        if task.status == AgentTaskStatus::Draft {
            let store = self.store.clone();
            let task = task.clone();
            tokio::task::spawn_blocking(move || {
                store.release_due_one_shot_task(&task.context, &task.task_id)
            })
            .await??;
        } else {
            self.run_local_task(
                task.context.clone(),
                task.task_id.clone(),
                current_timestamp_ms(),
                DEFAULT_PROJECT_WAKE_MAX_CONCURRENT,
            )
            .await
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        }
        Ok(())
    }

    async fn automatic_dispatch_enabled(
        &self,
        context: &AgentSchedulerContext,
    ) -> Result<bool, ApiError> {
        H::automatic_dispatch_enabled(context.scope().project_scope().tenant_scope())
            .await
            .map_err(map_scheduler_error)
    }

    fn task_graph_snapshot(
        &self,
        project_id: String,
        project_path: &AgentSchedulerContext,
    ) -> Result<AgentSchedulerTaskGraphResponse, ApiError> {
        self.store.initialize_project(project_path).map_err(map_scheduler_error)?;
        let graph = self.store.load_task_graph(project_path).map_err(map_scheduler_error)?;
        let tasks = graph
            .tasks()
            .map(|task| task_graph_task_to_dto(task, &graph))
            .collect::<Result<Vec<_>, _>>()?;
        let edges = graph
            .dependencies()
            .iter()
            .map(|dependency| AgentSchedulerTaskGraphEdgeDto {
                predecessor_task_id: dependency.predecessor.as_str().to_string(),
                successor_task_id: dependency.successor.as_str().to_string(),
            })
            .collect();
        Ok(AgentSchedulerTaskGraphResponse { project_id: project_id.into(), edges, tasks })
    }
}

#[path = "project_progress.rs"]
mod project_progress;
#[path = "store_routes.rs"]
mod routes;
#[path = "task_replies.rs"]
mod task_replies;

impl<H: GatewayExecutorHost> StoreBackedAgentSchedulerGateway<H> {
    async fn apply_policy_tick(
        &self,
        _project_id: Option<&str>,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        now_ms: TimestampMs,
        auto_promote_pool_tasks: bool,
    ) -> Result<AgentSchedulerPolicyOutcome, ApiError> {
        let config = AgentSchedulerPolicyConfig {
            auto_promote_pool_tasks,
            ..AgentSchedulerPolicyConfig::default()
        };
        let outcome = AgentSchedulerPolicyService::new(&self.store)
            .apply_project_policy(project_path, now_ms, &config)
            .map_err(map_scheduler_error)?;
        tracing::info!(
            project_path = %project_path.storage_project_path().display(),
            promoted = outcome.promoted_task_ids.len(),
            retries = outcome.retry_task_ids.len(),
            timeout_graces = outcome.timeout_grace_task_ids.len(),
            timed_out = outcome.timed_out_task_ids.len(),
            review = outcome.review_task_ids.len(),
            skipped_review = outcome.skipped_review_task_ids.len(),
            merge = outcome.merge_task_ids.len(),
            blocked = outcome.blocked_task_ids.len(),
            "agent scheduler policy tick applied"
        );
        Ok(outcome)
    }

    async fn apply_project_command(
        &self,
        project_id: &str,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &StoredAgentTask,
        command: AgentSchedulerCommandKindDto,
        max_concurrent: Option<u32>,
        now_ms: TimestampMs,
    ) -> Result<Option<StoredAgentRun>, ApiError> {
        match command {
            AgentSchedulerCommandKindDto::Start | AgentSchedulerCommandKindDto::Promote => {
                if start_command_is_idempotent_for_status(task.status) {
                    return Ok(None);
                }
                if task.status != AgentTaskStatus::Queued {
                    let lock = self.project_dispatch_lock(project_path);
                    let _guard = lock.lock().await;
                    self.queue_task_for_command(project_path, task, "success", now_ms)?;
                }
                self.run_project_task(project_path, &task.id, now_ms, max_concurrent).await
            }
            AgentSchedulerCommandKindDto::Retry => {
                if task.status != AgentTaskStatus::Failed {
                    return Err(ApiError::bad_request("retry requires a failed task"));
                }
                {
                    let lock = self.project_dispatch_lock(project_path);
                    let _guard = lock.lock().await;
                    self.queue_task_for_command(project_path, task, "retry", now_ms)?;
                }
                self.run_project_task(project_path, &task.id, now_ms, max_concurrent).await
            }
            AgentSchedulerCommandKindDto::Pause => {
                self.transition_for_command(
                    project_path,
                    &task.id,
                    AgentTaskStatus::Paused,
                    now_ms,
                )?;
                Ok(None)
            }
            AgentSchedulerCommandKindDto::Cancel => {
                self.transition_for_command(
                    project_path,
                    &task.id,
                    AgentTaskStatus::Cancelled,
                    now_ms,
                )?;
                Ok(None)
            }
            AgentSchedulerCommandKindDto::Archive => {
                self.transition_for_command(
                    project_path,
                    &task.id,
                    AgentTaskStatus::Archived,
                    now_ms,
                )?;
                Ok(None)
            }
            AgentSchedulerCommandKindDto::Merge => {
                self.merge_project_task(project_id, project_path, task, now_ms).await?;
                Ok(None)
            }
            AgentSchedulerCommandKindDto::Resume
            | AgentSchedulerCommandKindDto::Move
            | AgentSchedulerCommandKindDto::UpdateMetadata
            | AgentSchedulerCommandKindDto::SetAssignee
            | AgentSchedulerCommandKindDto::UpdateDetails
            | AgentSchedulerCommandKindDto::SoftDelete
            | AgentSchedulerCommandKindDto::Restore
            | AgentSchedulerCommandKindDto::ImportLegacyTask => Err(ApiError::bad_request(
                format!("unsupported agent scheduler command: {}", command_kind_key(command)),
            )),
        }
    }

    pub(crate) async fn apply_task_board_command(
        &self,
        project_id: &str,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        request: AgentSchedulerProjectCommandRequest,
        now_ms: TimestampMs,
    ) -> Result<AgentSchedulerProjectCommandResponse, ApiError> {
        let service = AgentTaskBoardService::new(&self.store);
        let command = request.command;
        let mut detail_wake = None;
        let outcome = match command {
            AgentSchedulerCommandKindDto::Move => {
                let payload = request.payload.move_task.ok_or_else(|| {
                    ApiError::bad_request("move command requires move_task payload")
                })?;
                let workflow = load_dispatch_workflow(&self.store, project_path)
                    .map_err(map_scheduler_error)?;
                self.validate_task_step_entry(
                    project_path,
                    task_id,
                    &payload.to_status_key,
                    &workflow,
                    None,
                )
                .await?;
                service
                    .move_task(project_path, task_id, payload, request.reason.as_deref(), now_ms)
                    .map_err(map_task_board_error)?
            }
            AgentSchedulerCommandKindDto::UpdateMetadata => {
                let patch = request.payload.metadata_update.ok_or_else(|| {
                    ApiError::bad_request(
                        "update_metadata command requires metadata_update payload",
                    )
                })?;
                if let Some(key) = patch.status_key.as_deref() {
                    let workflow = load_dispatch_workflow(&self.store, project_path)
                        .map_err(map_scheduler_error)?;
                    self.validate_task_step_entry(project_path, task_id, key, &workflow, None)
                        .await?;
                }
                service
                    .update_metadata(
                        project_path,
                        task_id,
                        patch,
                        request.reason.as_deref(),
                        now_ms,
                    )
                    .map_err(map_task_board_error)?
            }
            AgentSchedulerCommandKindDto::SetAssignee
            | AgentSchedulerCommandKindDto::UpdateDetails => {
                use task_scheduler::task_board::TaskBoardDetailUpdate;

                let change = if command == AgentSchedulerCommandKindDto::SetAssignee {
                    let assignee = request.payload.assignee.ok_or_else(|| {
                        ApiError::bad_request("set_assignee command requires assignee payload")
                    })?;
                    TaskBoardDetailUpdate::Assignee(assignee)
                } else {
                    let update = request.payload.detail_update.ok_or_else(|| {
                        ApiError::bad_request(
                            "update_details command requires detail_update payload",
                        )
                    })?;
                    TaskBoardDetailUpdate::Details(update)
                };
                service
                    .update_task_detail_field(
                        project_path,
                        task_id,
                        change,
                        request.reason.as_deref(),
                        now_ms,
                    )
                    .map_err(map_task_board_error)?
                    .map(|(outcome, wake)| {
                        detail_wake = Some(wake);
                        outcome
                    })
            }
            AgentSchedulerCommandKindDto::Archive => service
                .archive_task(project_path, task_id, request.reason.as_deref(), now_ms)
                .map_err(map_task_board_error)?,
            AgentSchedulerCommandKindDto::SoftDelete => service
                .soft_delete_task(project_path, task_id, request.reason.as_deref(), now_ms)
                .map_err(map_task_board_error)?,
            AgentSchedulerCommandKindDto::Restore => service
                .restore_task_checked(
                    project_path,
                    task_id,
                    request.reason.as_deref(),
                    now_ms,
                    request.payload.restore_archive_only,
                    None,
                )
                .map_err(map_task_board_error)?,
            AgentSchedulerCommandKindDto::ImportLegacyTask => {
                let legacy = request.payload.legacy_import.ok_or_else(|| {
                    ApiError::bad_request(
                        "import_legacy_task command requires legacy_import payload",
                    )
                })?;
                let import = service
                    .import_legacy_tasks(project_path, None, vec![legacy], false, now_ms)
                    .map_err(map_task_board_error)?;
                let task = import.tasks.into_iter().next();
                let event = import.events.into_iter().next();
                return Ok(AgentSchedulerProjectCommandResponse {
                    accepted: true,
                    task: task
                        .map(|task| {
                            task_board_task_to_dto_with_latest_run(
                                &self.store,
                                project_id,
                                project_path,
                                task,
                            )
                        })
                        .transpose()?,
                    event: event
                        .map(|event| task_board_event_to_dto(project_id, event))
                        .transpose()?,
                });
            }
            AgentSchedulerCommandKindDto::Start
            | AgentSchedulerCommandKindDto::Retry
            | AgentSchedulerCommandKindDto::Pause
            | AgentSchedulerCommandKindDto::Resume
            | AgentSchedulerCommandKindDto::Cancel
            | AgentSchedulerCommandKindDto::Promote
            | AgentSchedulerCommandKindDto::Merge => {
                return Err(ApiError::bad_request(format!(
                    "unsupported task board command dispatch: {}",
                    command_kind_key(command)
                )));
            }
        }
        .ok_or_else(|| ApiError::not_found("task not found"))?;
        if detail_wake.unwrap_or_else(|| {
            (outcome.task.status == AgentTaskStatus::Queued && !task_is_archived(&outcome.task))
                || phased_subtask_has_closed_status(&outcome.task)
        }) {
            self.wake_after_handoff(project_path)?;
        } else {
            self.note_scheduled_due_timestamp(outcome.task.next_scheduled_at.as_deref());
        }
        let task = task_board_task_to_dto_with_latest_run(
            &self.store,
            project_id,
            project_path,
            outcome.task,
        )?;
        let event = task_board_event_to_dto(project_id, outcome.event)?;
        Ok(AgentSchedulerProjectCommandResponse {
            accepted: true,
            task: Some(task),
            event: Some(event),
        })
    }

    async fn merge_project_task(
        &self,
        _project_id: &str,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &StoredAgentTask,
        now_ms: TimestampMs,
    ) -> Result<(), ApiError> {
        let message = "merge requires an explicit workflow using the permission-checked git_merge tool; configure and run that workflow";
        self.append_merge_diagnostic_log(project_path, task, now_ms, message);
        Err(ApiError::bad_request(message))
    }

    fn append_merge_diagnostic_log(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &StoredAgentTask,
        now_ms: TimestampMs,
        message: impl Into<String>,
    ) {
        let message = message.into();
        if let Err(error) = self.store.append_task_log(
            project_path,
            AppendAgentTaskLogRequest {
                task_id: task.id.clone(),
                run_id: None,
                timestamp_ms: now_ms,
                from_status: None,
                to_status: None,
                from_status_key: None,
                to_status_key: None,
                message: message.clone(),
            },
        ) {
            tracing::warn!(
                error = %error,
                task_id = task.id.as_str(),
                message = %message,
                "failed to append agent scheduler merge diagnostic log"
            );
        }
    }

    async fn run_project_task(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        now_ms: TimestampMs,
        max_concurrent: Option<u32>,
    ) -> Result<Option<StoredAgentRun>, ApiError> {
        tracing::info!(
            project_path = %project_path.storage_project_path().display(),
            task_id = task_id.as_str(),
            now_ms = now_ms.0,
            "agent scheduler project command dispatch requested"
        );
        let dispatch_lock = self.project_dispatch_lock(project_path);
        let _dispatch_guard = dispatch_lock.lock().await;
        let max_concurrent = normalize_project_wake_max_concurrent(max_concurrent);
        let task = self
            .store
            .load_task(project_path, task_id)
            .map_err(map_scheduler_error)?
            .ok_or_else(|| ApiError::not_found("task not found"))?;
        let workflow =
            load_dispatch_workflow(&self.store, project_path).map_err(map_scheduler_error)?;
        if !task_lifecycle_allows_dispatch(project_path, &task, &workflow) {
            return Ok(None);
        }
        self.run_local_task(
            owned_scheduler_context(project_path)?,
            task_id.clone(),
            now_ms,
            max_concurrent,
        )
        .await
        .map(|outcome| outcome.map(|outcome| outcome.run))
    }

    async fn fill_project_slots(
        &self,
        context: &AgentSchedulerContext,
        now_ms: TimestampMs,
        max_concurrent: usize,
    ) -> Result<Vec<AgentSchedulerDispatchedRunDto>, ApiError> {
        let lock = self.project_dispatch_lock(context);
        let _guard = lock.lock().await;
        let mut runs = Vec::new();
        if !self.automatic_dispatch_enabled(context).await? {
            return Ok(runs);
        }
        let mut missed = false;
        while runs.len() < max_concurrent {
            let task = match ready_queued_finite_task(&self.store, context, None) {
                Ok(Some(task)) => task,
                Ok(None) => break,
                Err(error) if !runs.is_empty() => {
                    tracing::warn!(%error, "scheduler refill could not refresh candidates");
                    break;
                }
                Err(error) => return Err(map_scheduler_error(error)),
            };
            match self.automatic_dispatch_enabled(context).await {
                Ok(true) => {}
                Ok(false) => break,
                Err(error) if !runs.is_empty() => {
                    tracing::warn!(%error, "scheduler refill could not refresh dispatch setting");
                    break;
                }
                Err(error) => return Err(error),
            }
            let run = self
                .run_local_task(context.clone(), task.id, now_ms, max_concurrent)
                .await
                .map(|outcome| {
                    outcome.map(|outcome| AgentSchedulerDispatchedRunDto {
                        task_id: outcome.task_id.as_str().to_owned(),
                        run_id: outcome.run.id.as_str().to_owned(),
                        outbox_message_id: None,
                    })
                });
            match run {
                Ok(Some(run)) => {
                    runs.push(run);
                    missed = false;
                }
                Ok(None) if !missed => missed = true,
                Ok(None) => break,
                Err(error) if !runs.is_empty() => {
                    tracing::warn!(%error, "scheduler refill stopped after partial dispatch");
                    break;
                }
                Err(error) => return Err(error),
            }
        }
        Ok(runs)
    }

    fn queue_task_for_command(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &StoredAgentTask,
        outcome: &str,
        now_ms: TimestampMs,
    ) -> Result<(), ApiError> {
        let current = self
            .store
            .load_task(project_path, &task.id)
            .map_err(map_scheduler_error)?
            .ok_or_else(|| ApiError::not_found("task not found"))?;
        if current.status == AgentTaskStatus::Queued {
            return Ok(());
        }
        let expected =
            if outcome == "retry" { AgentTaskStatus::Failed } else { AgentTaskStatus::Draft };
        if current.status != expected {
            return Err(ApiError::bad_request(format!(
                "command requires {} task, got {}",
                expected.as_str(),
                current.status.as_str()
            )));
        }
        let workflow =
            load_dispatch_workflow(&self.store, project_path).map_err(map_scheduler_error)?;
        let source = task_scheduler::task_board::task_board_status_key(&current);
        let bridge = task_scheduler::lifecycle_bridge::LifecycleBridge::new(&workflow);
        let target = bridge.resolve_status(&source).map_err(map_bad_request)?;
        let entry = task_scheduler::task_board::workflow_step_execution(&current)
            .map_err(map_bad_request)?;
        if entry.is_none() && target.runtime_status != AgentTaskStatus::Queued {
            return Err(ApiError::bad_request("current step does not hand off to an agent"));
        }
        let metadata = current.metadata.clone();
        self.store
            .transition_task_status_with_metadata(
                project_path,
                &task.id,
                AgentTaskStatus::Queued,
                metadata,
                now_ms,
            )
            .map_err(map_scheduler_command_error)?
            .ok_or_else(|| ApiError::not_found("task not found"))?;
        self.notify_dispatch();
        Ok(())
    }

    fn transition_for_command(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        to_status: AgentTaskStatus,
        now_ms: TimestampMs,
    ) -> Result<(), ApiError> {
        self.store
            .transition_task_status(project_path, task_id, to_status, now_ms)
            .map_err(map_scheduler_command_error)?
            .ok_or_else(|| ApiError::not_found("task not found"))?;
        Ok(())
    }

    async fn run_local_task(
        &self,
        project_path: AgentSchedulerContext,
        task_id: TaskId,
        now_ms: TimestampMs,
        max_concurrent: usize,
    ) -> Result<Option<LocalAgentRunnerOutcome>, ApiError> {
        tracing::info!(
            project_path = %project_path.storage_project_path().display(),
            task_id = task_id.as_str(),
            now_ms = now_ms.0,
            "agent scheduler local task start requested"
        );
        let request = LocalAgentRunnerRequest { task_id, now_ms };
        let start_store = self.store.clone();
        let start_executor = Arc::clone(&self.executor);
        let start_project_path = project_path.clone();
        let start_request = request.clone();
        let started = tokio::task::spawn_blocking(move || {
            let runner = LocalAgentRunner::new(&start_store, start_executor.as_ref());
            runner.start_once_with_limit(&start_project_path, start_request, Some(max_concurrent))
        })
        .await
        .map_err(|error| {
            ApiError::internal(format!("agent scheduler local runner join failed: {error}"))
        })?
        .map_err(map_scheduler_error)?;

        if let Some(started_run) = started.clone() {
            tracing::info!(
                project_path = %project_path.storage_project_path().display(),
                task_id = started_run.task_id.as_str(),
                run_id = started_run.run.id.as_str(),
                "agent scheduler local task started; background finish scheduled"
            );
            let finish_store = self.store.clone();
            let finish_executor = Arc::clone(&self.executor);
            let finish_project_path = project_path.clone();
            let finish_task_id = started_run.task_id.clone();
            let finish_run_id = started_run.run.id.clone();
            let finish_request = request;
            let runtime = self.background_runtime();
            let finish = runtime.spawn_blocking(H::scope_blocking_execution(move || {
                let runner = LocalAgentRunner::new(&finish_store, finish_executor.as_ref());
                if let Err(error) = runner.finish_started_run(
                    &finish_project_path,
                    &finish_task_id,
                    &finish_run_id,
                    finish_request,
                ) {
                    tracing::warn!(
                        error = %error,
                        task_id = finish_task_id.as_str(),
                        run_id = finish_run_id.as_str(),
                        "agent scheduler local runner background finish failed"
                    );
                }
            }));
            runtime.spawn(H::scope_execution(self.refill_after_local_run(
                project_path,
                max_concurrent,
                finish,
            )));
        } else {
            tracing::info!(
                project_path = %project_path.storage_project_path().display(),
                task_id = request.task_id.as_str(),
                "agent scheduler local task start skipped"
            );
        }

        Ok(started)
    }

    fn refill_after_local_run(
        &self,
        context: AgentSchedulerContext,
        max_concurrent: usize,
        finish: tokio::task::JoinHandle<()>,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'static>> {
        let gateway = self.clone();
        Box::pin(async move {
            if let Err(error) = finish.await {
                tracing::warn!(%error, "scheduler local finish could not be joined");
            }
            if let Err(error) =
                gateway.fill_project_slots(&context, current_timestamp_ms(), max_concurrent).await
            {
                tracing::warn!(%error, "scheduler local completion refill failed");
            }
        })
    }
}

#[path = "store_projection.rs"]
mod projection;
use projection::*;
pub use projection::{
    add_ms_or_saturate, bool_field, command_event_kind, command_kind_key, event_error_message,
    execution_slot_status, i64_field, legacy_task_board_status_key, map_bad_request,
    map_scheduler_command_error, map_task_board_error, non_empty_str,
    normalize_project_wake_max_concurrent, optional_text, owned_scheduler_context,
    parse_project_path, start_command_is_idempotent_for_status, string_array_field, string_field,
    task_board_status_category_from_metadata, task_board_status_key, task_board_write_command,
    u32_field, valid_merge_branch, workspace_context_from_value,
};

pub(crate) fn compute_automatic_dispatch_wait(
    next_due_hint_ms: &Mutex<Option<i64>>,
    now_ms: i64,
    had_error: bool,
) -> Duration {
    if had_error {
        return AUTOMATIC_DISPATCH_RETRY_WAIT;
    }
    let mut guard = next_due_hint_ms.lock().unwrap_or_else(|poison| poison.into_inner());
    match *guard {
        Some(due_ms) if due_ms <= now_ms => {
            *guard = None;
            AUTOMATIC_DISPATCH_IDLE_MAX_WAIT
        }
        Some(due_ms) => {
            let delta_ms = u64::try_from(due_ms.saturating_sub(now_ms)).unwrap_or(u64::MAX);
            Duration::from_millis(delta_ms)
                .clamp(AUTOMATIC_DISPATCH_MIN_WAIT, AUTOMATIC_DISPATCH_IDLE_MAX_WAIT)
        }
        None => AUTOMATIC_DISPATCH_IDLE_MAX_WAIT,
    }
}

pub(crate) fn parse_rfc3339_utc_ms(raw: &str) -> Option<i64> {
    let s = raw.trim();
    let bytes = s.as_bytes();
    if bytes.len() < 20 {
        return None;
    }
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || !matches!(bytes[10], b'T' | b't' | b' ')
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }
    let year: i64 = s[0..4].parse().ok()?;
    let month: u32 = s[5..7].parse().ok()?;
    let day: u32 = s[8..10].parse().ok()?;
    let hour: i64 = s[11..13].parse().ok()?;
    let minute: i64 = s[14..16].parse().ok()?;
    let second: i64 = s[17..19].parse().ok()?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }

    let mut rest = &s[19..];
    let mut millis: i64 = 0;
    if let Some(after_dot) = rest.strip_prefix('.') {
        let digits_len = after_dot.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits_len == 0 {
            return None;
        }
        let frac = &after_dot[..digits_len];
        let mut scale = 100_i64;
        for byte in frac.bytes().take(3) {
            millis += i64::from(byte - b'0') * scale;
            scale /= 10;
        }
        rest = &after_dot[digits_len..];
    }

    let offset_secs: i64 = if rest.eq_ignore_ascii_case("Z") {
        0
    } else if rest.len() == 6
        && matches!(rest.as_bytes()[0], b'+' | b'-')
        && rest.as_bytes()[3] == b':'
    {
        let sign: i64 = if rest.as_bytes()[0] == b'-' { -1 } else { 1 };
        let oh: i64 = rest[1..3].parse().ok()?;
        let om: i64 = rest[4..6].parse().ok()?;
        if !(0..=23).contains(&oh) || !(0..=59).contains(&om) {
            return None;
        }
        sign * (oh * 3600 + om * 60)
    } else {
        return None;
    };

    let days = days_from_civil(year, month, day);
    let secs = days
        .checked_mul(86_400)?
        .checked_add(hour * 3600 + minute * 60 + second)?
        .checked_sub(offset_secs)?;
    secs.checked_mul(1000)?.checked_add(millis)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64;
    let m = u64::from(month);
    let d = u64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}
