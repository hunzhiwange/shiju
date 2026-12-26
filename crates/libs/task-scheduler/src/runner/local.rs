use super::workspace_claim::WorkspaceClaim;
use std::path::{Path, PathBuf};
use std::process::Output;

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};
use vw_api_chat_identity::ReasoningEffortDto;
use vw_api_task_lifecycle::step_workflow::StepAgentExecutionOptions;
use vw_api_task::{TaskPoolWorkflowSnapshotDto, TaskPoolWorkflowStepHandoffDto};
use vw_api_transport::{TenantScope, common::TimestampMs};

use crate::domain::{RunId, TaskId};
use crate::engine::dispatch::{dispatch_status_key, load_dispatch_workflow, ready_queued_finite_task};
use crate::lifecycle_bridge::LifecycleBridge;
use crate::events::AgentEventKind;
use crate::state_machine::{AgentTaskKind, AgentTaskStatus};
use crate::store::artifacts::RecordTaskArtifactRequest;
use crate::store::events::AppendAgentEventRequest;
use crate::store::logs::{
    AgentSchedulerWorkspaceContext, AppendAgentTaskLogRequest,
};
use crate::store::runs::{
    AgentRunFinishStatus, ClaimReadyTaskRunRequest, StoredAgentRun,
};
use crate::store::tasks::StoredAgentTask;
use crate::store::{AgentSchedulerStorageContext, AgentSchedulerStore};

const DEFAULT_LOCAL_RUN_LEASE_DURATION_MS: i64 = 30 * 60 * 1_000;
const FINAL_REPLY_INSTRUCTION: &str =
    "本次执行结束后，请简短说明交付结果和阶段动作的实际结果，并结束本轮。";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalAgentRunnerRequest {
    pub task_id: TaskId,
    pub now_ms: TimestampMs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalAgentRunnerOutcome {
    pub task_id: TaskId,
    pub run: StoredAgentRun,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalAgentWorkspaceRequest {
    pub agent: Option<String>,
    pub tenant: TenantScope,
    pub project_path: PathBuf,
    pub task_id: TaskId,
    pub run_id: RunId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalAgentWorkspace {
    pub slot_id: Option<String>,
    pub path: String,
    pub branch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalAgentExecutionRequest {
    pub project_path: PathBuf,
    pub scheduler_context: crate::domain::AgentSchedulerContext,
    pub task_id: TaskId,
    pub run_id: RunId,
    pub title: String,
    pub prompt: String,
    pub model: Option<String>,
    pub agent: Option<String>,
    pub acp_agent: Option<String>,
    pub reasoning_effort: Option<ReasoningEffortDto>,
    /// Ordinary tasks only. Workflow choices belong to the recorded handoff.
    pub acp_native_selection: Option<vw_api_agent_scheduler::AcpNativeSelection>,
    pub workflow_execution: Option<StepAgentExecutionOptions>,
    pub workspace: LocalAgentWorkspace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalAgentExecutionOutput {
    pub raw_output: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalAgentWorkspaceRecycleRequest {
    pub tenant: TenantScope,
    pub project_path: PathBuf,
    pub task_id: TaskId,
    pub run_id: RunId,
    pub workspace: LocalAgentWorkspace,
    pub taint_reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalAgentWorkspaceReleaseRequest {
    pub tenant: TenantScope,
    pub project_path: PathBuf,
    pub task_id: TaskId,
    pub run_id: RunId,
    pub workspace: LocalAgentWorkspace,
}

#[derive(Debug, thiserror::Error)]
#[error("execution shutdown unconfirmed: {0}")]
pub struct ExecutionShutdownUnconfirmed(pub String);

pub trait LocalAgentExecutor {
    fn lease_workspace(&self, request: LocalAgentWorkspaceRequest) -> Result<LocalAgentWorkspace> {
        bail!(
            "local agent executor did not provide a task worktree lease for task {}",
            request.task_id.as_str()
        )
    }

    fn execute(&self, request: LocalAgentExecutionRequest) -> Result<LocalAgentExecutionOutput>;

    fn release_workspace(&self, _request: LocalAgentWorkspaceReleaseRequest) -> Result<()> {
        Ok(())
    }

    fn recycle_workspace(&self, _request: LocalAgentWorkspaceRecycleRequest) -> Result<()> {
        Ok(())
    }
}

pub struct LocalAgentRunner<'a, E>
where
    E: LocalAgentExecutor + ?Sized,
{
    store: &'a AgentSchedulerStore,
    executor: &'a E,
    lease_duration_ms: i64,
}

impl<'a, E> LocalAgentRunner<'a, E>
where
    E: LocalAgentExecutor + ?Sized,
{
    pub fn new(store: &'a AgentSchedulerStore, executor: &'a E) -> Self {
        Self { store, executor, lease_duration_ms: DEFAULT_LOCAL_RUN_LEASE_DURATION_MS }
    }

    pub fn run_once(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        request: LocalAgentRunnerRequest,
    ) -> Result<Option<LocalAgentRunnerOutcome>> {
        let Some(started) = self.start_once(project_path, request.clone())? else {
            return Ok(None);
        };
        let task_id = started.task_id.clone();
        let run_id = started.run.id.clone();
        self.finish_started_run(project_path, &task_id, &run_id, request)
    }

    pub fn start_once(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        request: LocalAgentRunnerRequest,
    ) -> Result<Option<LocalAgentRunnerOutcome>> {
        self.start_once_with_limit(project_path, request, None)
    }

    pub fn start_once_with_limit(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        request: LocalAgentRunnerRequest,
        max_concurrent: Option<usize>,
    ) -> Result<Option<LocalAgentRunnerOutcome>> {
        let Some(task) = self.store.load_task(project_path, &request.task_id)? else {
            return Ok(None);
        };
        if task.kind != AgentTaskKind::Finite {
            bail!("local runner only supports finite tasks: {}", task.id.as_str());
        }
        let Some(task) =
            ready_queued_finite_task(self.store, project_path, Some(&request.task_id))?
        else {
            return Ok(None);
        };

        let workflow = load_dispatch_workflow(self.store, project_path)?;
        let bridge = LifecycleBridge::new(&workflow);
        if crate::task_board::workflow_step_execution(&task)?.is_none() {
            bridge.execution_status_key(&dispatch_status_key(&task))?;
        }
        let projection = Map::new();

        let lock_root = super::workspace_claim::lock_root()?;
        static RUN_SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let sequence = RUN_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let owner = format!("local-run-{}-{}-{}-{sequence}", task.id.as_str(), request.now_ms.0, std::process::id());
        let run_id = RunId::new(owner.clone())?;
        let Some(claim) =
            WorkspaceClaim::acquire(&lock_root, project_path.storage_project_path(), owner)?
        else {
            return Ok(None);
        };

        let Some(run) = self.claim_ready_run(project_path, &task, &request, run_id, max_concurrent)? else {
            return Ok(None);
        };
        self.append_log(
            project_path,
            &task.id,
            Some(&run.id),
            request.now_ms,
            Some(AgentTaskStatus::Queued),
            Some(AgentTaskStatus::Assigned),
            "local runner assigned task",
        )?;
        self.append_event(
            project_path,
            &task.id,
            Some(&run.id),
            AgentEventKind::WorkerSelected,
            Some(AgentTaskStatus::Queued),
            Some(AgentTaskStatus::Assigned),
            "local runner selected task",
            json!({"dispatch_target": "local"}),
            request.now_ms,
        )?;

        if let Err(error) = self.advance_to_running(project_path, &task.id, &run.id, &request, projection) {
            self.store.finish_run(project_path, &run.id, AgentRunFinishStatus::Cancelled, request.now_ms, Some(error.to_string()))?;
            return Err(error);
        }
        let started_run = self.store.load_run(project_path, &run.id)?.unwrap_or(run);
        claim.retain(project_path.storage_project_path())?;
        Ok(Some(LocalAgentRunnerOutcome { task_id: task.id, run: started_run }))
    }

    pub fn finish_started_run(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        run_id: &RunId,
        request: LocalAgentRunnerRequest,
    ) -> Result<Option<LocalAgentRunnerOutcome>> {
        let Some(task) = self.store.load_task(project_path, task_id)? else {
            return Ok(None);
        };
        if task.kind != AgentTaskKind::Finite {
            bail!("local runner only supports finite tasks: {}", task.id.as_str());
        }
        anyhow::ensure!(request.task_id == *task_id, "runner request task mismatch");
        let run = self.store.load_run(project_path, run_id)?.context("execution run not found")?;
        anyhow::ensure!(run.task_id == *task_id, "execution run belongs to another task");
        let Some(mut claim) =
            WorkspaceClaim::take(project_path.storage_project_path(), run_id.as_str())?
        else {
            return Ok(None);
        };
        if task.status == AgentTaskStatus::Cancelled {
            self.store.finish_run(
                project_path,
                run_id,
                AgentRunFinishStatus::Cancelled,
                TimestampMs(chrono::Utc::now().timestamp_millis().max(0)),
                None,
            )?;
            return Ok(None);
        }
        if task.status != AgentTaskStatus::Running
            || task.metadata.get("task_board.active_run_id").and_then(Value::as_str) != Some(run_id.as_str()) {
            self.store.finish_run(project_path, run_id, AgentRunFinishStatus::Cancelled, request.now_ms, Some("task moved before execution".into()))?;
            return Ok(None);
        }
        let finished_run = match self.execute_running_task(project_path, &task, run_id, &request) {
            Err(error) if error.downcast_ref::<ExecutionShutdownUnconfirmed>().is_some() => {
                claim.retain_unconfirmed(project_path.storage_project_path())?;
                tracing::error!(run_id = run_id.as_str(), %error, "retaining occupied execution directory");
                return Err(error);
            }
            result => result?,
        };
        claim.release(run_id.as_str())?;
        Ok(Some(LocalAgentRunnerOutcome { task_id: task.id, run: finished_run }))
    }

    fn claim_ready_run(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &StoredAgentTask,
        request: &LocalAgentRunnerRequest,
        run_id: RunId,
        max_concurrent: Option<usize>,
    ) -> Result<Option<StoredAgentRun>> {
        let lease_expires_at_ms = add_ms(request.now_ms, self.lease_duration_ms)
            .context("local run lease expiry timestamp overflow")?;
        self.store.claim_ready_task_run_with_limit(
            project_path,
            ClaimReadyTaskRunRequest {
                run_id,
                task_id: task.id.clone(),
                lease_acquired_at_ms: request.now_ms,
                lease_expires_at_ms: Some(lease_expires_at_ms),
            },
            max_concurrent,
        )
    }

    fn advance_to_running(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        run_id: &RunId,
        request: &LocalAgentRunnerRequest,
        projection: Map<String, Value>,
    ) -> Result<()> {
        let dispatched_at_ms = add_ms(request.now_ms, 1)?;
        self.transition_and_log(
            project_path,
            task_id,
            run_id,
            AgentTaskStatus::Assigned,
            AgentTaskStatus::Dispatched,
            dispatched_at_ms,
            "local dispatch prepared",
        )?;

        let acknowledged_at_ms = add_ms(request.now_ms, 2)?;
        self.transition_and_log(
            project_path,
            task_id,
            run_id,
            AgentTaskStatus::Dispatched,
            AgentTaskStatus::Acknowledged,
            acknowledged_at_ms,
            "local worker acknowledged dispatch",
        )?;

        let running_at_ms = add_ms(request.now_ms, 3)?;
        if !self.store.update_task_for_run(project_path, task_id, run_id, Some(AgentTaskStatus::Running), projection, running_at_ms)? {
            bail!("task moved before local start");
        }
        self.store
            .heartbeat_run(
                project_path,
                run_id,
                running_at_ms,
                add_ms(running_at_ms, self.lease_duration_ms)?,
            )?
            .with_context(|| format!("run disappeared before local start: {}", run_id.as_str()))?;
        self.append_log(
            project_path,
            task_id,
            Some(run_id),
            running_at_ms,
            Some(AgentTaskStatus::Acknowledged),
            Some(AgentTaskStatus::Running),
            "local execution started",
        )?;
        self.append_event(
            project_path,
            task_id,
            Some(run_id),
            AgentEventKind::RunStarted,
            Some(AgentTaskStatus::Acknowledged),
            Some(AgentTaskStatus::Running),
            "local execution started",
            json!({"dispatch_target": "local"}),
            running_at_ms,
        )?;
        Ok(())
    }

    fn execute_running_task(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &StoredAgentTask,
        run_id: &RunId,
        request: &LocalAgentRunnerRequest,
    ) -> Result<StoredAgentRun> {
        let workflow = match load_dispatch_workflow(self.store, project_path) {
            Ok(workflow) => workflow,
            Err(error) => {
                return self.fail_running_task(
                    project_path,
                    task,
                    run_id,
                    request,
                    None,
                    error.to_string(),
                );
            }
        };
        let route = (|| -> Result<_> {
            let entry = crate::task_board::workflow_step_execution(task)?;
            let step = if let Some(entry) = &entry {
                Some(&entry.handoff)
            } else if crate::task_board::has_workflow_entry(task) {
                let key = dispatch_status_key(task);
                Some(&LifecycleBridge::new(&workflow).step(&key)?.handoff)
            } else {
                None
            };
            if let Some(step) = step {
                let TaskPoolWorkflowStepHandoffDto::Agent { agent_id, execution, .. } = step else {
                    bail!("workflow step does not hand off to an agent");
                };
                let options = execution.clone().unwrap_or_default();
                return Ok((Some(agent_id.clone()), None, options.model.clone(),
                    options.reasoning_effort, None, Some(options)));
            }
            let acp_agent = execution_acp_agent(task);
            let agent = execution_agent(task, acp_agent.as_deref());
            let selection = task_native_selection(task)?;
            Ok((agent, acp_agent, execution_model(task), reasoning_effort_from_metadata(&task.metadata)?,
                selection, None))
        })();
        let (agent, acp_agent, model, reasoning_effort, acp_native_selection, workflow_execution) =
            match route {
                Ok(route) => route,
                Err(error) => return self.fail_running_task(
                    project_path, task, run_id, request, None, error.to_string(),
                ),
            };
        let scope = project_path.storage_scope()?;
        let tenant = scope.project_scope().tenant_scope();
        let workspace_request = LocalAgentWorkspaceRequest {
            agent: agent.clone().or_else(|| acp_agent.clone()),
            tenant: tenant.clone(),
            project_path: project_path.storage_project_path().to_path_buf(),
            task_id: task.id.clone(),
            run_id: run_id.clone(),
        };

        let workspace = match self.executor.lease_workspace(workspace_request) {
            Ok(workspace) => workspace,
            Err(error) => {
                return self.fail_running_task(
                    project_path,
                    task,
                    run_id,
                    request,
                    None,
                    error.to_string(),
                );
            }
        };
        if let Err(error) = self.record_workspace(
            project_path,
            &task.id,
            run_id,
            &workspace,
            add_ms(request.now_ms, 4)?,
        ) {
            self.executor.release_workspace(LocalAgentWorkspaceReleaseRequest {
                tenant: tenant.clone(),
                project_path: project_path.storage_project_path().to_path_buf(),
                task_id: task.id.clone(),
                run_id: run_id.clone(),
                workspace: workspace.clone(),
            })?;
            return Err(error);
        }
        let workflow_enabled = workflow_execution.as_ref().is_some_and(|handoff| handoff.workflow_enabled);
        let execution = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.executor.execute(LocalAgentExecutionRequest {
                project_path: project_path.storage_project_path().to_path_buf(),
                task_id: task.id.clone(),
                run_id: run_id.clone(),
                scheduler_context: crate::domain::AgentSchedulerContext::new(project_path.storage_scope()?, project_path.storage_project_path())?,
                title: task.title.clone(),
                prompt: execution_prompt(task, &workflow),
                model,
                agent,
                acp_agent,
                reasoning_effort,
                acp_native_selection,
                workflow_execution,
                workspace: workspace.clone(),
            })
        }))
        .unwrap_or_else(|_| Err(ExecutionShutdownUnconfirmed("executor panicked".into()).into()));

        if let Err(error) = &execution
            && error.downcast_ref::<ExecutionShutdownUnconfirmed>().is_some()
        {
            return Err(execution.unwrap_err());
        }
        let logical_slot = workspace.slot_id.is_none();
        let release_workspace = || {
            self.executor.release_workspace(LocalAgentWorkspaceReleaseRequest {
                tenant: tenant.clone(),
                project_path: project_path.storage_project_path().to_path_buf(),
                task_id: task.id.clone(),
                run_id: run_id.clone(),
                workspace: workspace.clone(),
            })
        };
        let current_task = self.store.load_task(project_path, &task.id)?;
        let current_run = self
            .store
            .load_run(project_path, run_id)?
            .context("execution run disappeared during shutdown")?;
        let latest_run = self.store.load_latest_run_for_task(project_path, &task.id)?;
        let mut execution = execution;
        if workflow_enabled {
            let has_step = current_task.as_ref().is_some_and(|task| {
                (task.status == AgentTaskStatus::Running
                    && task.metadata["task_board.active_run_id"].as_str() == Some(run_id.as_str()))
                    || crate::task_board::task_was_moved_by_run(task, run_id)
            });
            let stopped_at = TimestampMs(chrono::Utc::now().timestamp_millis().max(0));
            let expired = current_run.lease_expires_at_ms.is_some_and(|expires| expires <= stopped_at);
            let superseded = latest_run.as_ref().is_none_or(|run| run.id != *run_id);
            if !has_step || superseded || current_run.status != crate::domain::AgentRunStatus::Running {
                release_workspace()?;
                if current_run.status != crate::domain::AgentRunStatus::Running {
                    return Ok(current_run);
                }
                return self.store.finish_run(
                    project_path,
                    run_id,
                    AgentRunFinishStatus::Cancelled,
                    stopped_at,
                    Some("workflow execution stopped after losing its run or lease".into()),
                )?.context("stopped workflow run disappeared");
            }
            if expired && execution.is_ok() {
                execution = Err(anyhow::anyhow!("workflow execution lease expired"));
            }
        }
        if current_task.as_ref().is_some_and(|task| {
            task.status == AgentTaskStatus::Cancelled
                && task.metadata.get("task_board.active_run_id").and_then(Value::as_str) == Some(run_id.as_str())
        })
            && current_run.status == crate::domain::AgentRunStatus::Running
        {
            if logical_slot {
                release_workspace()?;
            }
            return self
                .store
                .finish_run(
                    project_path,
                    run_id,
                    AgentRunFinishStatus::Cancelled,
                    TimestampMs(chrono::Utc::now().timestamp_millis().max(0)),
                    Some("execution stopped after cancellation".into()),
                )?
                .context("cancelled execution run disappeared");
        }
        if current_run.status != crate::domain::AgentRunStatus::Running
            || latest_run.is_none_or(|run| run.id != *run_id)
        {
            if logical_slot {
                release_workspace()?;
            }
            return Ok(current_run);
        }

        match execution {
            Ok(output) => {
                let completed = self.complete_running_task(
                    project_path,
                    task,
                    run_id,
                    request,
                    &workspace,
                    output.raw_output,
                );
                if logical_slot || (workflow_enabled && completed.is_ok()) {
                    release_workspace()?;
                }
                completed.or_else(|error| {
                    self.fail_running_task(
                        project_path,
                        task,
                        run_id,
                        request,
                        Some(&workspace),
                        error.to_string(),
                    )
                })
            }
            Err(error) => {
                let message = error.to_string();
                let failed = self.fail_running_task(
                    project_path,
                    task,
                    run_id,
                    request,
                    Some(&workspace),
                    message.clone(),
                )?;
                self.executor.recycle_workspace(LocalAgentWorkspaceRecycleRequest {
                    tenant: tenant.clone(),
                    project_path: project_path.storage_project_path().to_path_buf(),
                    task_id: task.id.clone(),
                    run_id: run_id.clone(),
                    workspace,
                    taint_reason: message,
                })?;
                Ok(failed)
            }
        }
    }



    fn complete_running_task(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &StoredAgentTask,
        run_id: &RunId,
        request: &LocalAgentRunnerRequest,
        workspace: &LocalAgentWorkspace,
        raw_output: String,
    ) -> Result<StoredAgentRun> {
        let submitted_at_ms = add_ms(request.now_ms, 5)?;
        self.sync_task_workspace_metadata(project_path, task, run_id, workspace, submitted_at_ms)?;
        let step_retained = self.store.update_task_for_run(project_path, &task.id, run_id,
            Some(AgentTaskStatus::Completed), Map::new(), submitted_at_ms)?;
        let (from, to, message) = if step_retained {
            (Some(AgentTaskStatus::Running), Some(AgentTaskStatus::Completed), "local execution completed; step retained")
        } else {
            (None, None, "local execution completed after the task moved")
        };
        self.append_log(project_path, &task.id, Some(run_id), submitted_at_ms,
            from, to, message)?;
        self.append_event(project_path, &task.id, Some(run_id), AgentEventKind::RunCompleted,
            from, to, message, json!({"dispatch_target": "local", "outcome": "success"}), submitted_at_ms)?;
        self.record_execution_artifact(
            project_path,
            &task.id,
            run_id,
            Some(workspace),
            true,
            Some(raw_output.as_str()),
            None,
            submitted_at_ms,
        )?;

        let finished = self
            .store
            .finish_run(
                project_path,
                run_id,
                AgentRunFinishStatus::Succeeded,
                submitted_at_ms,
                None,
            )?
            .with_context(|| {
                format!("run disappeared before local submission: {}", run_id.as_str())
            })?;
        Ok(finished)
    }

    fn sync_task_workspace_metadata(
        &self, project_path: &(impl AgentSchedulerStorageContext + ?Sized), task: &StoredAgentTask,
        run_id: &RunId, workspace: &LocalAgentWorkspace, now: TimestampMs,
    ) -> Result<()> {
        if workspace.slot_id.is_some() && workspace.branch.is_some() {
            let patch = Map::from_iter([
                ("selected_worktree_slot_id".into(), json!(workspace.slot_id)),
                ("selected_worktree_path".into(), json!(workspace.path)),
                ("selected_worktree_branch".into(), json!(workspace.branch)),
                ("merge_source_branch".into(), json!(workspace.branch)),
            ]);
            self.store.update_task_for_run(project_path, &task.id, run_id, None, patch, now)?;
        }
        Ok(())
    }

    fn fail_running_task(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &StoredAgentTask,
        run_id: &RunId,
        request: &LocalAgentRunnerRequest,
        workspace: Option<&LocalAgentWorkspace>,
        error_message: String,
    ) -> Result<StoredAgentRun> {
        let failed_at_ms = add_ms(request.now_ms, 5)?;
        let source_key = dispatch_status_key(task);
        let to_status_key = source_key.clone();
        let to_status = AgentTaskStatus::Failed;
        self.record_execution_artifact(
            project_path,
            &task.id,
            run_id,
            workspace,
            false,
            None,
            Some(error_message.as_str()),
            failed_at_ms,
        )?;
        let finished = self.store.finish_run(
            project_path,
            run_id,
            AgentRunFinishStatus::Failed,
            failed_at_ms,
            Some(error_message.clone()),
        )?.context("run disappeared before local failure")?;

        self.store.update_task_for_run(project_path, &task.id, run_id, Some(to_status), Map::new(), failed_at_ms)?;
        let message = format!("local execution failed: {error_message}");
        self.store.append_task_log(project_path, AppendAgentTaskLogRequest {
            task_id: task.id.clone(),
            run_id: Some(run_id.clone()),
            timestamp_ms: failed_at_ms,
            from_status: Some(AgentTaskStatus::Running),
            to_status: Some(to_status),
            from_status_key: Some(source_key.clone()),
            to_status_key: Some(to_status_key.clone()),
            message: message.clone(),
        })?;
        self.store.append_event(project_path, AppendAgentEventRequest {
            task_id: Some(task.id.clone()),
            run_id: Some(run_id.clone()),
            worker_id: None,
            team_id: None,
            kind: AgentEventKind::RunFailed,
            from_status: Some(AgentTaskStatus::Running),
            to_status: Some(to_status),
            from_status_key: Some(source_key),
            to_status_key: Some(to_status_key),
            message,
            payload: json!({"dispatch_target": "local", "error": error_message}),
            created_at_ms: failed_at_ms,
        })?;
        Ok(finished)
    }

    fn transition_and_log(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        run_id: &RunId,
        from_status: AgentTaskStatus,
        to_status: AgentTaskStatus,
        timestamp_ms: TimestampMs,
        message: impl Into<String>,
    ) -> Result<()> {
        if !self.store.update_task_for_run(project_path, task_id, run_id, Some(to_status), Map::new(), timestamp_ms)? {
            bail!("task moved during local transition");
        }
        self.append_log(
            project_path,
            task_id,
            Some(run_id),
            timestamp_ms,
            Some(from_status),
            Some(to_status),
            message,
        )
    }

    fn append_log(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        run_id: Option<&RunId>,
        timestamp_ms: TimestampMs,
        from_status: Option<AgentTaskStatus>,
        to_status: Option<AgentTaskStatus>,
        message: impl Into<String>,
    ) -> Result<()> {
        self.store.append_task_log(
            project_path,
            AppendAgentTaskLogRequest {
                task_id: task_id.clone(),
                run_id: run_id.cloned(),
                timestamp_ms,
                from_status,
                to_status,
                from_status_key: None,
                to_status_key: None,
                message: message.into(),
            },
        )?;
        Ok(())
    }

    fn append_event(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        run_id: Option<&RunId>,
        kind: AgentEventKind,
        from_status: Option<AgentTaskStatus>,
        to_status: Option<AgentTaskStatus>,
        message: impl Into<String>,
        payload: Value,
        created_at_ms: TimestampMs,
    ) -> Result<()> {
        self.store.append_event(
            project_path,
            AppendAgentEventRequest {
                task_id: Some(task_id.clone()),
                run_id: run_id.cloned(),
                worker_id: None,
                team_id: None,
                kind,
                from_status,
                to_status,
                from_status_key: None,
                to_status_key: None,
                message: message.into(),
                payload,
                created_at_ms,
            },
        )?;
        Ok(())
    }

    fn record_workspace(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        run_id: &RunId,
        workspace: &LocalAgentWorkspace,
        timestamp_ms: TimestampMs,
    ) -> Result<()> {
        self.store.record_task_artifact(project_path, RecordTaskArtifactRequest {
            task_id: task_id.clone(), run_id: Some(run_id.clone()),
            kind: "execution_workspace".into(), name: "execution workspace".into(),
            path: Some(workspace.path.clone()),
            payload: json!({"path": workspace.path, "slot_id": workspace.slot_id, "branch": workspace.branch}),
            created_at_ms: timestamp_ms,
        })?;
        if let (Some(slot_id), Some(branch)) = (&workspace.slot_id, &workspace.branch) {
            self.store
                .record_run_workspace_context(
                    project_path,
                    task_id,
                    run_id,
                    AgentSchedulerWorkspaceContext {
                        slot_id: slot_id.clone(),
                        path: workspace.path.clone(),
                        branch: branch.clone(),
                    },
                    timestamp_ms,
                )?
                .context("run disappeared before workspace record")?;
        }
        self.append_log(
            project_path,
            task_id,
            Some(run_id),
            timestamp_ms,
            None,
            None,
            match (&workspace.slot_id, &workspace.branch) {
                (Some(slot_id), Some(branch)) => format!(
                    "local worktree lease recorded: slot={} branch={} path={}",
                    slot_id,
                    branch,
                    truncate_log_text(&workspace.path, 240)
                ),
                _ => format!(
                    "local execution workspace recorded: path={}",
                    truncate_log_text(&workspace.path, 240)
                ),
            },
        )?;
        Ok(())
    }

    fn record_execution_artifact(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        run_id: &RunId,
        workspace: Option<&LocalAgentWorkspace>,
        success: bool,
        output: Option<&str>,
        error: Option<&str>,
        timestamp_ms: TimestampMs,
    ) -> Result<()> {
        self.store.record_task_artifact(
            project_path,
            RecordTaskArtifactRequest {
                task_id: task_id.clone(),
                run_id: Some(run_id.clone()),
                kind: "execution_result".to_string(),
                name: "execution-result.json".to_string(),
                path: Some(format!(
                    "shared/tasks/{}/artifacts/execution-result.json",
                    task_id.as_str()
                )),
                payload: execution_artifact_payload(success, output, error, workspace),
                created_at_ms: timestamp_ms,
            },
        )?;
        Ok(())
    }
}

pub fn git_has_staged_changes(workspace_path: &Path) -> Result<bool> {
    let output = run_git(workspace_path, &["diff", "--cached", "--quiet"])?;
    match output.status.code() {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => bail!("git diff --cached failed: {}", git_output_detail(&output)),
    }
}

pub fn run_git_ok(workspace_path: &Path, args: &[&str]) -> Result<Output> {
    let output = run_git(workspace_path, args)?;
    if output.status.success() {
        return Ok(output);
    }
    bail!("git {} failed: {}", args.join(" "), git_output_detail(&output))
}

fn run_git(workspace_path: &Path, args: &[&str]) -> Result<Output> {
    shell_command::git_std_command()
        .current_dir(workspace_path)
        .args(args)
        .output()
        .with_context(|| format!("run git {} in {}", args.join(" "), workspace_path.display()))
}

pub fn git_output_detail(output: &Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    match (stdout.is_empty(), stderr.is_empty()) {
        (true, true) => format!("exit status {}", output.status),
        (false, true) => stdout,
        (true, false) => stderr,
        (false, false) => format!("{stdout}\n{stderr}"),
    }
}

pub fn add_ms(timestamp: TimestampMs, delta_ms: i64) -> Result<TimestampMs> {
    Ok(TimestampMs(timestamp.0.checked_add(delta_ms).context("timestamp overflow")?))
}

pub fn truncate_log_text(value: &str, max_chars: usize) -> String {
    let trimmed = value.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let keep = max_chars.saturating_sub(3);
    let mut truncated: String = trimmed.chars().take(keep).collect();
    truncated.push_str("...");
    truncated
}

fn task_prompt(task: &StoredAgentTask) -> &str {
    task.metadata
        .get("prompt")
        .and_then(Value::as_str)
        .filter(|prompt| !prompt.trim().is_empty())
        .unwrap_or(&task.title)
        .trim()
}


pub fn execution_prompt(task: &StoredAgentTask, workflow: &TaskPoolWorkflowSnapshotDto) -> String {
    let mut prompt = task_prompt(task).to_owned();
    let status_key = crate::task_board::task_board_status_key(task);
    let entry = crate::task_board::workflow_step_execution(task).ok().flatten();
    let configured_handoff = LifecycleBridge::new(workflow).step(&status_key)
        .ok().map(|step| &step.handoff);
    let handoff = entry.as_ref().map(|entry| &entry.handoff).or(configured_handoff);
    let instructions = match handoff {
        Some(TaskPoolWorkflowStepHandoffDto::Agent { instructions, .. })
            if crate::task_board::has_workflow_entry(task) => Some(instructions.clone()),
        _ => execution_metadata_string(task, "task_board.step_instructions"),
    };
    if let Some(instructions) = instructions.as_deref().filter(|value| !value.trim().is_empty()) {
        prompt.push_str("\n\n");
        prompt.push_str(instructions);
    }
    let plan_enabled = matches!(handoff,
        Some(TaskPoolWorkflowStepHandoffDto::Agent { execution: Some(options), .. }) if options.workflow_enabled);
    if let Some(TaskPoolWorkflowStepHandoffDto::Agent { completion_status_key, return_status_key, .. }) = handoff
    {
        prompt.push_str("\n\n【调度器阶段流转】\n");
        if completion_status_key.is_some()
            || (entry.is_none() && workflow.completion_status_key(&status_key).is_some())
        {
            prompt.push_str(if plan_enabled {
                "本阶段已配置完成动作，仅由调度收尾会话执行。\n"
            } else {
                "满足本阶段的交付和验收条件后，在最终回复前调用 `move_workflow_step`，参数为 `{\"action\":\"complete\"}`。\n"
            });
        }
        if return_status_key.is_some() {
            prompt.push_str(if plan_enabled {
                "本阶段已配置退回动作，仅由调度收尾会话执行。\n"
            } else {
                "发现需要上一环节返工或补充输入、当前阶段无法解决时，在最终回复前调用 `move_workflow_step`，参数为 `{\"action\":\"return\"}`，并在回复中说明退回原因。\n"
            });
        }
        prompt.push_str(
            "工作流配置决定流转目标。工具调用成功后结束本阶段。没有适用动作时说明原因。动作失败时如实报告工具结果。",
        );
    }

    if !plan_enabled {
        prompt.push_str("\n\n");
        prompt.push_str(FINAL_REPLY_INSTRUCTION);
    }
    prompt
}

pub fn task_native_selection(
    task: &StoredAgentTask,
) -> Result<Option<vw_api_agent_scheduler::AcpNativeSelection>> {
    if crate::task_board::has_workflow_entry(task) {
        return Ok(None);
    }
    match task.metadata.as_object() {
        Some(fields) => native_selection_from_metadata(fields),
        None => Ok(None),
    }
}

pub fn native_selection_from_metadata(
    metadata: &Map<String, Value>,
) -> Result<Option<vw_api_agent_scheduler::AcpNativeSelection>> {
    let model = metadata.get("model").and_then(Value::as_str).map(str::trim);
    let backend = metadata.get("acp_agent").and_then(Value::as_str)
        .map(str::trim).filter(|name| !name.is_empty())
        .and_then(|name| normalize_acp_agent(name.to_owned()));
    if model == Some(vw_api_agent_scheduler::TASK_MODEL_ACP_NATIVE) {
        anyhow::ensure!(backend.is_some(), "native task requires an ACP backend");
    }
    let Some(value) = metadata.get("acp_native_selection") else {
        return Ok(None);
    };
    let selection = serde_json::from_value(value.clone())
        .map_err(|_| anyhow::anyhow!("invalid stored acp_native_selection"))?;
    vw_api_agent_scheduler::validate_task_native_selection(
        &selection, model, backend.as_deref(),
        metadata.get("reasoning_effort").is_some_and(|value| !value.is_null()),
    ).map_err(anyhow::Error::msg)?;
    Ok(Some(selection))
}

pub fn execution_model(task: &StoredAgentTask) -> Option<String> {
    execution_metadata_string(task, "model")
}

pub fn execution_agent(task: &StoredAgentTask, acp_agent: Option<&str>) -> Option<String> {
    let agent = execution_metadata_string(task, "agent")?;
    if acp_agent.is_some() && agent.eq_ignore_ascii_case("main") {
        return None;
    }
    Some(agent)
}

pub fn execution_acp_agent(task: &StoredAgentTask) -> Option<String> {
    execution_metadata_string(task, "acp_agent").and_then(normalize_acp_agent)
}

pub fn normalize_acp_agent(value: String) -> Option<String> {
    match value.to_ascii_lowercase().as_str() {
        "default" | "acp" | "internal" => None,
        _ => Some(value),
    }
}

pub fn execution_metadata_string(task: &StoredAgentTask, key: &str) -> Option<String> {
    task.metadata
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub fn object_metadata(value: Value) -> Result<Map<String, Value>> {
    match value {
        Value::Object(map) => Ok(map),
        Value::Null => Ok(Map::new()),
        _ => bail!("task metadata must be a JSON object"),
    }
}

pub fn execution_artifact_payload(
    success: bool,
    output: Option<&str>,
    error: Option<&str>,
    workspace: Option<&LocalAgentWorkspace>,
) -> Value {
    json!({
        "success": success,
        "output": output,
        "error": error,
        "workspace": workspace.map(|workspace| {
            json!({
                "slot_id": workspace.slot_id,
                "path": workspace.path,
                "branch": workspace.branch,
            })
        }),
    })
}

pub fn reasoning_effort_from_metadata(
    metadata: &Value,
) -> Result<Option<ReasoningEffortDto>> {
    metadata
        .get("reasoning_effort")
        .cloned()
        .filter(|value| !value.is_null())
        .map(|value| {
            serde_json::from_value(value).context("invalid task metadata field reasoning_effort")
        })
        .transpose()
}
