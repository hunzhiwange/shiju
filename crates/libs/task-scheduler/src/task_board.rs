use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};
use vw_api_chat_identity::ReasoningEffortDto;
use vw_api_agent_scheduler::{
    AgentSchedulerCommandKindDto, AgentSchedulerLegacyTaskImportDto,
    AgentSchedulerMoveTaskPayloadDto, AgentSchedulerTaskMetadataPatchDto, AgentTaskStatusDto,
    AgentSchedulerTaskReleaseSelection, TASK_AFFECTED_VERSION_IDS_METADATA_KEY, TASK_RELEASE_IDS_METADATA_KEY,
    TASK_LABEL_IDS_METADATA_KEY, TASK_MODULE_IDS_METADATA_KEY, TASK_PROPERTY_VALUES_METADATA_KEY,
    AgentSchedulerTaskResolution, TASK_RESOLUTION_METADATA_KEY, TASK_RESOLVED_AT_METADATA_KEY, TASK_RESOLVED_METADATA_KEY,
    AgentSchedulerTaskBoardDetailUpdate, AgentSchedulerTaskDetailChange, AgentSchedulerTaskType, TASK_TYPE_METADATA_KEY,
    AgentSchedulerTaskTitleColorChange, TASK_TITLE_COLOR_METADATA_KEY,
};
use vw_api_transport::common::TimestampMs;
use vw_api_task::{TaskPoolStatus, TaskPoolWorkflowSnapshotDto, TaskPoolWorkflowStepHandoffDto};

use crate::domain::TaskId;
use crate::events::AgentEventKind;
use crate::lifecycle_bridge::status_category_key;
use crate::state_machine::{AgentTaskKind, AgentTaskStatus};
use crate::store::events::{AppendAgentEventRequest, StoredAgentEvent};
use crate::store::logs::AppendAgentTaskLogRequest;
use crate::store::tasks::{
    AgentTaskBoardEdit, AgentTaskBoardPropertyUpdate, AgentTaskBoardUpdate, NewAgentTask,
    StoredAgentTask, validate_task_label_ids, validate_task_module_ids,
};
use crate::store::{AgentSchedulerStorageContext, AgentSchedulerStore};

pub mod detail;

pub const WORKFLOW_STEP_EXECUTION_KEY: &str = "task_board.step_execution";
const LEGACY_EXECUTION_OVERRIDE_KEY: &str = "task_board.execution_agent_override";
const STEP_ENTRY_REVISION_KEY: &str = "task_board.entry_revision";
const STEP_INSTRUCTIONS_KEY: &str = "task_board.step_instructions";
pub(crate) const EXECUTION_ROUTING_KEYS: [&str; 5] =
    ["agent", "acp_agent", "model", "reasoning_effort", "acp_native_selection"];
const WORKFLOW_MOVED_BY_RUN_KEY: &str = "task_board.workflow_moved_by_run";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WorkflowStepExecution {
    pub entry_revision: u64,
    pub status_key: String,
    pub handoff: TaskPoolWorkflowStepHandoffDto,
}

pub fn workflow_step_execution(task: &StoredAgentTask) -> Result<Option<WorkflowStepExecution>> {
    let Some(value) = task.metadata.get(WORKFLOW_STEP_EXECUTION_KEY) else {
        return Ok(None);
    };
    let execution: WorkflowStepExecution = serde_json::from_value(value.clone())
        .context("invalid workflow step execution snapshot")?;
    anyhow::ensure!(
        task.metadata[STEP_ENTRY_REVISION_KEY].as_u64() == Some(execution.entry_revision)
            && task_board_status_key(task) == execution.status_key
            && matches!(execution.handoff, TaskPoolWorkflowStepHandoffDto::Agent { .. }),
        "workflow step execution snapshot does not match the current entry",
    );
    if let TaskPoolWorkflowStepHandoffDto::Agent { execution: Some(options), .. } = &execution.handoff {
        options.validate().map_err(anyhow::Error::msg)?;
    }
    Ok(Some(execution))
}

pub fn has_workflow_entry(task: &StoredAgentTask) -> bool {
    task.kind == AgentTaskKind::Finite
        && (task.metadata.get(STEP_ENTRY_REVISION_KEY).is_some()
            || task.metadata.get("task_board.workflow_id").is_some()
            || (task.metadata.get("task_board.legacy_updated_at_ms").is_some()
                && task.metadata.get("model").and_then(Value::as_str)
                    != Some(vw_api_agent_scheduler::TASK_MODEL_ACP_NATIVE)))
}

pub fn clear_workflow_step_metadata(metadata: &mut Map<String, Value>) {
    for key in [
        WORKFLOW_STEP_EXECUTION_KEY,
        LEGACY_EXECUTION_OVERRIDE_KEY,
        STEP_ENTRY_REVISION_KEY,
        STEP_INSTRUCTIONS_KEY,
        "task_board.active_run_id",
        WORKFLOW_MOVED_BY_RUN_KEY,
        "task_board.status_role",
    ] {
        metadata.remove(key);
    }
}

pub fn clear_task_execution_routing(metadata: &mut Map<String, Value>) {
    for key in EXECUTION_ROUTING_KEYS {
        metadata.remove(key);
    }
}

pub(crate) fn task_was_moved_by_run(task: &StoredAgentTask, run_id: &crate::domain::RunId) -> bool {
    let marker = &task.metadata[WORKFLOW_MOVED_BY_RUN_KEY];
    marker["run_id"].as_str() == Some(run_id.as_str())
        && marker["status"].as_str() == Some(task.status.as_str())
        && !metadata_bool(&task.metadata, "task_board.deleted")
        && !metadata_bool(&task.metadata, "task_board.archived")
}

pub fn create_native_task(
    store: &AgentSchedulerStore,
    context: &(impl AgentSchedulerStorageContext + ?Sized),
    task: task_types::Task,
) -> Result<task_types::Task> {
    let request_id = uuid::Uuid::new_v4().to_string();
    let metadata = native_task_metadata(&task);
    let (created, _) = store.create_task_with_numbering(
        context,
        NewAgentTask {
            id: TaskId::new(request_id.clone())?,
            title: native_task_title(&task),
            kind: AgentTaskKind::Finite,
            status: agent_status_from_status_key(task.status.to_string_key())
                .unwrap_or(AgentTaskStatus::Queued),
            spec_uri: format!("shared/tasks/{request_id}/spec.md"),
            meta_uri: format!("shared/tasks/{request_id}/meta.json"),
            assigned_to: None,
            team_id: None,
            room_id: None,
            project_room_id: None,
            delegated_to_team: None,
            schedule: None,
            timezone: None,
            next_scheduled_at: None,
            last_executed_at: None,
            dag: Vec::new(),
            metadata,
            created_at_ms: TimestampMs(i64::try_from(task.created_at_ms)?),
        },
        None,
        true,
    )?;
    let task_id = created.id;
    store.update_task_board_task(
        context,
        &task_id,
        AgentTaskBoardUpdate {
            title: None,
            status: None,
            metadata: created.metadata,
            updated_at_ms: TimestampMs(i64::try_from(task.updated_at_ms)?),
        },
    )?;
    for log in &task.logs {
        store.append_task_log(
            context,
            AppendAgentTaskLogRequest {
                task_id: task_id.clone(),
                run_id: None,
                timestamp_ms: TimestampMs(i64::try_from(log.timestamp_ms)?),
                from_status: log
                    .status_from
                    .and_then(|status| agent_status_from_status_key(status.to_string_key())),
                to_status: log
                    .status_to
                    .and_then(|status| agent_status_from_status_key(status.to_string_key())),
                from_status_key: log.status_from.map(|status| status.to_string_key().to_string()),
                to_status_key: log.status_to.map(|status| status.to_string_key().to_string()),
                message: log.message.clone(),
            },
        )?;
    }
    load_native_task(store, context, &task_id)?.context("created native task disappeared")
}

pub fn load_native_task(
    store: &AgentSchedulerStore,
    context: &(impl AgentSchedulerStorageContext + ?Sized),
    task_id: &TaskId,
) -> Result<Option<task_types::Task>> {
    store
        .load_task(context, task_id)?
        .map(|stored| stored_native_task(store, context, stored))
        .transpose()
}

pub fn list_native_tasks(
    store: &AgentSchedulerStore,
    context: &(impl AgentSchedulerStorageContext + ?Sized),
) -> Result<Vec<task_types::Task>> {
    store
        .list_tasks(context, super::store::tasks::AgentTaskFilter::default())?
        .into_iter()
        .map(|stored| stored_native_task(store, context, stored))
        .collect()
}

fn native_task_title(task: &task_types::Task) -> String {
    [&task.description, &task.prompt, &task.id]
        .into_iter()
        .find(|value| !value.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| task.id.clone())
}

fn native_task_metadata(task: &task_types::Task) -> Value {
    json!({
        "task_board.status_key": task.status.to_string_key(),
        "priority": task.priority,
        "order_no": task.order,
        "assignee": task.assignee,
        "model": task.model,
        "executor_id": task.executor.id(),
        "description": task.description,
        "prompt": task.prompt,
        "deleted": task.deleted,
        "archived": task.archived,
        "auto_promote_delay_ms": task.auto_promote_delay_ms,
        "last_error": task.last_error,
        "pause_reason": task.pause_reason,
        "retry_count": task.retry_count,
        "last_active_at_ms": task.last_active_at_ms,
        "execution_started_at_ms": task.execution_started_at_ms,
        "last_execution_duration_ms": task.last_execution_duration_ms,
        "merge_source_branch": task.merge_source_branch,
        "merge_target_branch": task.merge_target_branch,
        "selected_worktree_path": task.selected_worktree_path,
    })
}

fn stored_native_task(
    store: &AgentSchedulerStore,
    context: &(impl AgentSchedulerStorageContext + ?Sized),
    stored: StoredAgentTask,
) -> Result<task_types::Task> {
    let fields = stored.metadata.pointer("/legacy_task_pool/fields").unwrap_or(&stored.metadata);
    let status_key = stored
        .metadata
        .get("task_board.status_key")
        .and_then(Value::as_str)
        .unwrap_or_else(|| legacy_task_board_status_key(stored.status));
    let logs = store
        .list_task_logs(context, &stored.id)?
        .into_iter()
        .map(|log| task_types::TaskLogEntry {
            timestamp_ms: u64::try_from(log.timestamp_ms.0).unwrap_or_default(),
            status_from: log
                .from_status_key
                .as_deref()
                .and_then(task_types::TaskStatus::parse_key),
            status_to: log
                .to_status_key
                .as_deref()
                .and_then(task_types::TaskStatus::parse_key),
            message: log.message,
        })
        .collect();
    Ok(task_types::Task {
        id: stored.id.as_str().to_string(),
        priority: metadata_u32(fields, "priority"),
        assignee: metadata_string_or(fields, "assignee", "agent"),
        model: metadata_string_or(fields, "model", ""),
        executor: metadata_string(fields, "executor_id")
            .or_else(|| metadata_string(fields, "acp_agent"))
            .and_then(task_types::TaskExecutorBackend::from_id)
            .unwrap_or(task_types::TaskExecutorBackend::Internal),
        description: metadata_string(fields, "description")
            .unwrap_or(stored.title.as_str())
            .to_string(),
        prompt: metadata_string_or(fields, "prompt", ""),
        status: task_types::TaskStatus::parse_key(status_key)
            .unwrap_or(task_types::TaskStatus::Pool),
        created_at_ms: u64::try_from(stored.created_at_ms.0).unwrap_or_default(),
        updated_at_ms: u64::try_from(stored.updated_at_ms.0).unwrap_or_default(),
        logs,
        order: metadata_u32(fields, "order_no"),
        deleted: metadata_bool(fields, "deleted"),
        archived: metadata_bool(fields, "archived"),
        auto_promote_delay_ms: metadata_u64_optional(fields, "auto_promote_delay_ms"),
        last_error: metadata_owned_string(fields, "last_error"),
        pause_reason: metadata_owned_string(fields, "pause_reason"),
        retry_count: metadata_u32(fields, "retry_count"),
        last_active_at_ms: metadata_u64(fields, "last_active_at_ms"),
        execution_started_at_ms: metadata_u64_optional(fields, "execution_started_at_ms"),
        last_execution_duration_ms: metadata_u64_optional(fields, "last_execution_duration_ms"),
        merge_source_branch: metadata_owned_string(fields, "merge_source_branch"),
        merge_target_branch: metadata_owned_string(fields, "merge_target_branch"),
        selected_worktree_path: metadata_owned_string(fields, "selected_worktree_path"),
    })
}

fn metadata_string<'a>(metadata: &'a Value, key: &str) -> Option<&'a str> {
    metadata.get(key).and_then(Value::as_str)
}

fn metadata_owned_string(metadata: &Value, key: &str) -> Option<String> {
    metadata_string(metadata, key).map(str::to_string)
}

fn metadata_string_or(metadata: &Value, key: &str, fallback: &str) -> String {
    metadata_string(metadata, key).unwrap_or(fallback).to_string()
}

fn metadata_u64(metadata: &Value, key: &str) -> u64 {
    metadata.get(key).and_then(Value::as_u64).unwrap_or_default()
}

fn metadata_u64_optional(metadata: &Value, key: &str) -> Option<u64> {
    metadata.get(key).and_then(Value::as_u64)
}

fn metadata_u32(metadata: &Value, key: &str) -> u32 {
    metadata_u64(metadata, key).try_into().unwrap_or_default()
}

fn metadata_bool(metadata: &Value, key: &str) -> bool {
    metadata.get(key).and_then(Value::as_bool).unwrap_or_default()
}

pub struct AgentTaskBoardService<'a> {
    store: &'a AgentSchedulerStore,
}

pub struct AgentTaskBoardWriteOutcome {
    pub task: StoredAgentTask,
    pub event: StoredAgentEvent,
}

pub enum TaskBoardDetailUpdate {
    Assignee(String),
    Details(AgentSchedulerTaskBoardDetailUpdate),
}

pub struct AgentTaskBoardLegacyImportOutcome {
    pub imported: u32,
    pub skipped: u32,
    pub tasks: Vec<StoredAgentTask>,
    pub events: Vec<StoredAgentEvent>,
}

impl<'a> AgentTaskBoardService<'a> {
    pub fn new(store: &'a AgentSchedulerStore) -> Self {
        Self { store }
    }

    pub fn move_task(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        payload: AgentSchedulerMoveTaskPayloadDto,
        reason: Option<&str>,
        now_ms: TimestampMs,
    ) -> Result<Option<AgentTaskBoardWriteOutcome>> {
        self.move_task_checked(project_path, task_id, payload, reason, now_ms, None)
    }

    pub fn move_task_checked(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        payload: AgentSchedulerMoveTaskPayloadDto,
        reason: Option<&str>,
        now_ms: TimestampMs,
        expected_parent: Option<&TaskId>,
    ) -> Result<Option<AgentTaskBoardWriteOutcome>> {
        let workflow = Some(crate::engine::dispatch::load_dispatch_workflow(self.store, project_path)?);
        let to_status_key = required_text(payload.to_status_key, "to_status_key")?;
        let outcome = self.store.edit_task_board_task(project_path, task_id, Default::default(), |current| {
            if let Some(parent) = expected_parent {
                detail::ensure_current_subtask(current, parent)?;
            }
            let from = task_board_status_key(current);
            if let Some(expected) = payload.from_status_key.as_deref().and_then(non_empty_str)
                && expected != from && to_status_key != from {
                bail!("task {} is in status_key {}, not {}", task_id.as_str(), from, expected);
            }
            let mut metadata = object_metadata(current.metadata.clone())?;
            if let Some(order) = payload.order_no { metadata.insert("order_no".into(), json!(order)); }
            let status = if from != to_status_key {
                Some(match workflow.as_ref() {
                    Some(workflow) => apply_workflow_status(workflow, &to_status_key, &mut metadata)?,
                    None => bail!("configure a workflow before moving tasks"),
                })
            } else { None };
            Ok(AgentTaskBoardUpdate { title: None, status, metadata: Value::Object(metadata), updated_at_ms: now_ms })
        })?;
        let Some(edit) = outcome else { return Ok(None); };
        let from_status_key = task_board_status_key(&edit.before);
        Ok(Some(self.audit_task_board_write(
            project_path,
            edit,
            AgentSchedulerCommandKindDto::Move,
            AgentEventKind::HumanIntervened,
            Some(from_status_key),
            Some(to_status_key),
            reason,
            now_ms,
        )?))
    }

    pub fn move_running_task(
        &self, context: &(impl AgentSchedulerStorageContext + ?Sized), task_id: &TaskId,
        run_id: &crate::domain::RunId, return_to_previous: bool, now: TimestampMs,
        validate: impl FnOnce(&vw_api_task::TaskPoolWorkflowStepHandoffDto) -> Result<()> + Send,
    ) -> Result<StoredAgentTask> {
        let run = self.store.load_run(context, run_id)?.context("run not found")?;
        anyhow::ensure!(run.task_id == *task_id && run.status == crate::domain::AgentRunStatus::Running,
            "run does not own a running task");
        let workflow = crate::engine::dispatch::load_dispatch_workflow(self.store, context)?;
        let snapshot = self.store.load_task(context, task_id)?.context("task not found")?;
        let source = task_board_status_key(&snapshot);
        let bridge = crate::lifecycle_bridge::LifecycleBridge::new(&workflow);
        let entry = workflow_step_execution(&snapshot)?;
        let handoff = match &entry {
            Some(entry) => &entry.handoff,
            None => &bridge.step(&source)?.handoff,
        };
        let TaskPoolWorkflowStepHandoffDto::Agent { return_status_key, completion_status_key, execution, .. } = handoff else {
            bail!("current step has no agent handoff");
        };
        if execution.as_ref().is_some_and(|handoff| handoff.workflow_enabled) {
            anyhow::ensure!(run.lease_expires_at_ms.is_none_or(|expires| now < expires),
                "workflow run lease expired");
        }
        let target = if return_to_previous {
            return_status_key.as_deref()
        } else if entry.is_some() {
            completion_status_key.as_deref()
        } else {
            workflow.completion_status_key(&source)
        }.context("step has no configured target for this action")?.to_owned();
        validate(&bridge.step(&target)?.handoff)?;
        let outcome = self.store.edit_task_board_task(context, task_id, Default::default(), |current| {
            anyhow::ensure!(current.metadata.get("task_board.active_run_id").and_then(Value::as_str) == Some(run_id.as_str())
                && current.status == AgentTaskStatus::Running
                && !metadata_bool(&current.metadata, "task_board.deleted"), "run no longer owns this workflow step");
            anyhow::ensure!(
                task_board_status_key(current) == source
                    && current.metadata.get(STEP_ENTRY_REVISION_KEY) == snapshot.metadata.get(STEP_ENTRY_REVISION_KEY),
                "workflow step changed before action",
            );
            let mut metadata = object_metadata(current.metadata.clone())?;
            let status = apply_workflow_status(&workflow, &target, &mut metadata)?;
            metadata.insert(WORKFLOW_MOVED_BY_RUN_KEY.into(), json!({
                "run_id": run_id.as_str(), "status": status.as_str(),
            }));
            Ok(AgentTaskBoardUpdate { title: None, status: Some(status), metadata: Value::Object(metadata), updated_at_ms: now })
        })?.context("task not found")?;
        let from = task_board_status_key(&outcome.before);
        let to = task_board_status_key(&outcome.after);
        Ok(self.audit_task_board_write(context, outcome, AgentSchedulerCommandKindDto::Move,
            AgentEventKind::HumanIntervened, Some(from), Some(to), Some("current run moved workflow step"), now)?.task)
    }

    pub fn update_metadata(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        mut patch: AgentSchedulerTaskMetadataPatchDto,
        reason: Option<&str>,
        now_ms: TimestampMs,
    ) -> Result<Option<AgentTaskBoardWriteOutcome>> {
        let workflow = Some(crate::engine::dispatch::load_dispatch_workflow(self.store, project_path)?);
        let labels = if patch.label_ids.as_ref().is_some_and(|ids| !ids.is_empty()) || !patch.label_changes.is_empty() {
            self.store.load_task_labels(project_path)?
        } else {
            Vec::new()
        };
        let modules = if patch.module_ids.as_ref().is_some_and(|ids| !ids.is_empty()) || !patch.module_changes.is_empty() {
            self.store.load_task_modules(project_path)?
        } else {
            Vec::new()
        };
        let version_changes = [
            (TASK_AFFECTED_VERSION_IDS_METADATA_KEY, patch.affected_version_selection.take()),
            (TASK_RELEASE_IDS_METADATA_KEY, patch.release_selection.take()),
        ];
        let releases = if version_changes.iter().any(|(_, selection)| {
            matches!(selection, Some(AgentSchedulerTaskReleaseSelection::Set { selected: true, .. }))
        }) {
            self.store.load_task_releases(project_path)?
        } else {
            Vec::new()
        };
        let property_changes = std::mem::take(&mut patch.property_changes);
        let properties_changed = !property_changes.is_empty();
        anyhow::ensure!(patch.label_ids.is_none() || patch.label_changes.is_empty(), "provide label_ids or label_changes");
        anyhow::ensure!(patch.module_ids.is_none() || patch.module_changes.is_empty(), "provide module_ids or module_changes");
        let outcome = self.store.edit_task_board_task(project_path, task_id, property_changes, |current| {
            let from_status_key = task_board_status_key(current);
            anyhow::ensure!(
                patch.agent.is_none() && patch.acp_agent.is_none()
                    && (current.kind != AgentTaskKind::Finite
                        || (patch.model.is_none() && patch.reasoning_effort.is_none()))
                    && (patch.acp_native_selection.is_none()
                        || (!has_workflow_entry(current) && patch.status_key.is_none()
                            && !crate::store::runs::task_status_allows_run(current.status))),
                "use workflow step handoff to change execution routing",
            );
            if workflow.is_some() && (patch.status.clone().is_some_and(|s| task_status_from_dto(s) != current.status)
                || patch.workflow_id.is_some() || patch.status_category.is_some()) {
                bail!("use workflow step handoff to change execution routing or runtime state");
            }
            if patch.task_type.is_some() || patch.resolution.is_some() || patch.resolved.is_some() {
                anyhow::ensure!(!metadata_bool(&current.metadata, "task_board.deleted"), "task has been deleted");
            }
            let title = optional_required_text(patch.title.clone(), "task title")?;
            let mut status = patch.status.clone().map(task_status_from_dto);
            let mut metadata = object_metadata(current.metadata.clone())?;
            if !patch.label_changes.is_empty() || patch.label_ids.is_some() || properties_changed
                || !patch.module_changes.is_empty() || patch.module_ids.is_some()
                || patch.title_color.is_some()
                || version_changes.iter().any(|(_, selection)| selection.is_some())
            {
                anyhow::ensure!(
                    current.status != AgentTaskStatus::Archived
                        && !metadata_bool(&current.metadata, "task_board.deleted")
                        && !metadata_bool(&current.metadata, "task_board.archived"),
                    "task is no longer editable"
                );
            }
            if !patch.label_changes.is_empty() {
                patch.label_ids = Some(detail::apply_catalog_changes(
                    &metadata, TASK_LABEL_IDS_METADATA_KEY, std::mem::take(&mut patch.label_changes),
                ));
            }
            if !patch.module_changes.is_empty() {
                patch.module_ids = Some(detail::apply_catalog_changes(
                    &metadata, TASK_MODULE_IDS_METADATA_KEY, std::mem::take(&mut patch.module_changes),
                ));
            }
            if let Some(ids) = patch.label_ids.take() {
                patch.label_ids = Some(validate_task_label_ids(ids, &labels, &current.metadata)?);
            }
            if let Some(ids) = patch.module_ids.take() {
                patch.module_ids = Some(validate_task_module_ids(ids, &modules, &current.metadata)?);
            }
            for (key, selection) in version_changes {
                if let Some(selection) = selection {
                    detail::apply_release_selection(&mut metadata, key, selection, &releases)?;
                }
            }
            apply_metadata_patch(&mut metadata, patch, now_ms)?;
            if let Some(workflow) = workflow.as_ref() {
                let status_key = metadata.get("task_board.status_key").and_then(Value::as_str)
                    .unwrap_or(&from_status_key);
                let previous_key = current.metadata.get("task_board.status_key")
                    .and_then(Value::as_str).unwrap_or(&from_status_key);
                if status_key != previous_key {
                    let status_key = status_key.to_owned();
                    status = Some(apply_workflow_status(workflow, &status_key, &mut metadata)?);
                }
            }
            Ok(AgentTaskBoardUpdate {
                title,
                status,
                metadata: Value::Object(metadata),
                updated_at_ms: now_ms,
            })
        })?;
        let Some(edit) = outcome else {
            return Ok(None);
        };
        let from_status_key = task_board_status_key(&edit.before);
        let to_status_key = task_board_status_key(&edit.after);
        Ok(Some(self.audit_task_board_write(
            project_path,
            edit,
            AgentSchedulerCommandKindDto::UpdateMetadata,
            AgentEventKind::HumanIntervened,
            Some(from_status_key),
            Some(to_status_key),
            reason,
            now_ms,
        )?))
    }

    pub fn update_task_detail_field(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        update: TaskBoardDetailUpdate,
        reason: Option<&str>,
        now_ms: TimestampMs,
    ) -> Result<Option<(AgentTaskBoardWriteOutcome, bool)>> {
        use {AgentSchedulerTaskBoardDetailUpdate as Update, AgentSchedulerTaskDetailChange as Change};

        let (command, changes_parent) = match &update {
            TaskBoardDetailUpdate::Assignee(_) => (AgentSchedulerCommandKindDto::SetAssignee, false),
            TaskBoardDetailUpdate::Details(update) =>
                (AgentSchedulerCommandKindDto::UpdateDetails, matches!(update, Update::Parent { .. })),
        };
        let no_properties = AgentTaskBoardPropertyUpdate::Set(Default::default());
        let (change, properties) = match update {
            TaskBoardDetailUpdate::Assignee(assignee) => (Some(Change::SetAssignee { assignee }), no_properties),
            TaskBoardDetailUpdate::Details(Update::StartDate { date }) =>
                (Some(Change::SetStartDate { date }), no_properties),
            TaskBoardDetailUpdate::Details(Update::DueDate { date }) =>
                (Some(Change::SetDueDate { date }), no_properties),
            TaskBoardDetailUpdate::Details(Update::Parent { parent_task_id }) =>
                (Some(Change::SetParent { parent_task_id }), no_properties),
            TaskBoardDetailUpdate::Details(Update::AppendPropertyItem { field_id, item }) =>
                (None, AgentTaskBoardPropertyUpdate::Append { field_id, item }),
        };
        let outcome = self.store.edit_task_board_task_with_property_update(
            project_path,
            task_id,
            properties,
            None,
            |current, load_task| {
                anyhow::ensure!(
                    current.status != AgentTaskStatus::Archived
                        && !metadata_bool(&current.metadata, "task_board.archived")
                        && !metadata_bool(&current.metadata, "task_board.deleted"),
                    "task is no longer editable"
                );
                let mut metadata = object_metadata(current.metadata.clone())?;
                if let Some(change) = change {
                    detail::apply_change(&mut metadata, "", change, None, now_ms, task_id, load_task)?;
                }
                Ok((
                    AgentTaskBoardUpdate {
                        title: None,
                        status: None,
                        metadata: Value::Object(metadata),
                        updated_at_ms: TimestampMs(now_ms.0.max(current.updated_at_ms.0)),
                    },
                    None,
                ))
            },
        )?;
        let Some(edit) = outcome else {
            return Ok(None);
        };
        let status_key = task_board_status_key(&edit.before);
        let wake = changes_parent && detail::subtask_phase(&edit.before.metadata).is_some();
        let outcome = self.audit_task_board_write(
            project_path,
            edit,
            command,
            AgentEventKind::HumanIntervened,
            Some(status_key.clone()),
            Some(status_key),
            reason,
            now_ms,
        )?;
        Ok(Some((outcome, wake)))
    }

    pub fn archive_task(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        reason: Option<&str>,
        now_ms: TimestampMs,
    ) -> Result<Option<AgentTaskBoardWriteOutcome>> {
        self.archive_task_checked(project_path, task_id, reason, now_ms, None)
    }

    pub fn archive_task_checked(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        reason: Option<&str>,
        now_ms: TimestampMs,
        expected_parent: Option<&TaskId>,
    ) -> Result<Option<AgentTaskBoardWriteOutcome>> {
        let outcome = self.store.edit_task_board_task(project_path, task_id, Default::default(), |current| {
            if let Some(parent) = expected_parent {
                detail::ensure_current_subtask(current, parent)?;
            }
            anyhow::ensure!(!metadata_bool(&current.metadata, "task_board.deleted"), "task has been deleted");
            let mut metadata = object_metadata(current.metadata.clone())?;
            mark_task_archived(&mut metadata, now_ms);
            Ok(AgentTaskBoardUpdate {
                title: None,
                status: None,
                metadata: Value::Object(metadata),
                updated_at_ms: now_ms,
            })
        })?;
        let Some(edit) = outcome else { return Ok(None) };
        let from_status_key = task_board_status_key(&edit.before);
        Ok(Some(self.audit_task_board_write(
            project_path,
            edit,
            AgentSchedulerCommandKindDto::Archive,
            AgentEventKind::TaskArchived,
            Some(from_status_key.clone()),
            Some(from_status_key),
            reason,
            now_ms,
        )?))
    }

    pub fn soft_delete_task(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        reason: Option<&str>,
        now_ms: TimestampMs,
    ) -> Result<Option<AgentTaskBoardWriteOutcome>> {
        self.soft_delete_task_checked(project_path, task_id, reason, now_ms, None)
    }

    pub fn soft_delete_task_checked(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        reason: Option<&str>,
        now_ms: TimestampMs,
        expected_parent: Option<&TaskId>,
    ) -> Result<Option<AgentTaskBoardWriteOutcome>> {
        let outcome = self.store.edit_task_board_task(project_path, task_id, Default::default(), |current| {
            if let Some(parent) = expected_parent {
                detail::ensure_current_subtask(current, parent)?;
            }
            let mut metadata = object_metadata(current.metadata.clone())?;
            metadata.insert("task_board.previous_status_key".to_owned(), json!(task_board_status_key(current)));
            metadata.insert("task_board.deleted".to_owned(), json!(true));
            metadata.insert("task_board.deleted_at_ms".to_owned(), json!(now_ms.0));
            clear_selected_worktree_metadata(&mut metadata);
            Ok(AgentTaskBoardUpdate {
                title: None,
                status: None,
                metadata: Value::Object(metadata),
                updated_at_ms: now_ms,
            })
        })?;
        let Some(edit) = outcome else { return Ok(None) };
        let from_status_key = task_board_status_key(&edit.before);
        Ok(Some(self.audit_task_board_write(
            project_path,
            edit,
            AgentSchedulerCommandKindDto::SoftDelete,
            AgentEventKind::HumanIntervened,
            Some(from_status_key.clone()),
            Some(from_status_key),
            reason,
            now_ms,
        )?))
    }

    pub fn restore_task(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        reason: Option<&str>,
        now_ms: TimestampMs,
    ) -> Result<Option<AgentTaskBoardWriteOutcome>> {
        self.restore_task_checked(project_path, task_id, reason, now_ms, false, None)
    }

    pub fn restore_task_checked(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        reason: Option<&str>,
        now_ms: TimestampMs,
        archive_only: bool,
        expected_parent: Option<&TaskId>,
    ) -> Result<Option<AgentTaskBoardWriteOutcome>> {
        let outcome = self.store.edit_task_board_task(project_path, task_id, Default::default(), |current| {
            if let Some(parent) = expected_parent {
                detail::ensure_subtask_membership(current, parent)?;
            }
            if archive_only {
                anyhow::ensure!(!metadata_bool(&current.metadata, "task_board.deleted"), "task has been deleted");
                if !task_is_archived(current) {
                    return Ok(AgentTaskBoardUpdate {
                        title: None,
                        status: None,
                        metadata: current.metadata.clone(),
                        updated_at_ms: current.updated_at_ms,
                    });
                }
            }
            let mut metadata = object_metadata(current.metadata.clone())?;
            metadata.remove("task_board.deleted");
            metadata.remove("task_board.deleted_at_ms");
            metadata.remove("task_board.archived");
            metadata.remove("task_board.archived_at_ms");
            let status = legacy_archive_workflow_status(current).map(|(status, key)| {
                metadata.insert("task_board.status_key".to_owned(), json!(key));
                status
            });
            metadata.remove("task_board.previous_status_key");
            metadata.remove("task_board.previous_agent_status");
            Ok(AgentTaskBoardUpdate {
                title: None,
                status,
                metadata: Value::Object(metadata),
                updated_at_ms: now_ms,
            })
        })?;
        let Some(edit) = outcome else { return Ok(None) };
        let from_status_key = task_board_status_key(&edit.before);
        let to_status_key = task_board_status_key(&edit.after);
        Ok(Some(self.audit_task_board_write(
            project_path,
            edit,
            AgentSchedulerCommandKindDto::Restore,
            AgentEventKind::TaskResumed,
            Some(from_status_key),
            Some(to_status_key),
            reason,
            now_ms,
        )?))
    }

    pub fn import_legacy_tasks(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        workflow: Option<TaskPoolWorkflowSnapshotDto>,
        tasks: Vec<AgentSchedulerLegacyTaskImportDto>,
        dry_run: bool,
        now_ms: TimestampMs,
    ) -> Result<AgentTaskBoardLegacyImportOutcome> {
        let current = self.store.load_task_board_workflow(project_path)?;
        if let Some(candidate) = workflow.as_ref() {
            candidate.validate_for_schedule().map_err(anyhow::Error::msg)?;
            if !dry_run && current.is_none()
                && let Some(conflict) =
                    self.store.replace_task_board_workflow(project_path, None, candidate)?
                {
                    anyhow::bail!("{conflict}");
                }
        }
        let workflow = current.or(workflow);

        let mut imported = 0;
        let mut skipped = 0;
        let mut imported_tasks = Vec::new();
        let mut events = Vec::new();
        for legacy in tasks {
            let task_id = TaskId::new(legacy.task_id.as_ref().to_string())?;
            if let Some(existing) = self.store.load_task(project_path, &task_id)? {
                skipped += 1;
                imported_tasks.push(existing);
                continue;
            }
            if dry_run {
                skipped += 1;
                continue;
            }

            let task = new_task_from_legacy_import(legacy, workflow.as_ref())?;
            let created = self.store.create_task(project_path, task)?;
            let updated_at_ms =
                timestamp_field(&created.metadata, "task_board.legacy_updated_at_ms")
                    .unwrap_or(created.updated_at_ms);
            let stored = if updated_at_ms != created.updated_at_ms {
                self.store
                    .update_task_board_task(
                        project_path,
                        &created.id,
                        AgentTaskBoardUpdate {
                            title: None,
                            status: None,
                            metadata: created.metadata.clone(),
                            updated_at_ms,
                        },
                    )?
                    .with_context(|| {
                        format!(
                            "legacy imported task disappeared after timestamp update: {}",
                            created.id.as_str()
                        )
                    })?
            } else {
                created
            };
            let event = self.append_audit_event(
                project_path,
                &stored,
                AgentEventKind::ImportedLegacyTask,
                None,
                Some(task_board_status_key(&stored)),
                "imported legacy desktop task",
                AgentSchedulerCommandKindDto::ImportLegacyTask,
                now_ms,
            )?;
            self.append_audit_log(
                project_path,
                &stored,
                None,
                None,
                Some(task_board_status_key(&stored)),
                "imported legacy desktop task",
                now_ms,
            )?;
            imported += 1;
            imported_tasks.push(stored);
            events.push(event);
        }

        Ok(AgentTaskBoardLegacyImportOutcome { imported, skipped, tasks: imported_tasks, events })
    }

    fn audit_task_board_write(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        edit: AgentTaskBoardEdit,
        command: AgentSchedulerCommandKindDto,
        event_kind: AgentEventKind,
        from_status_key: Option<String>,
        to_status_key: Option<String>,
        reason: Option<&str>,
        now_ms: TimestampMs,
    ) -> Result<AgentTaskBoardWriteOutcome> {
        let AgentTaskBoardEdit { before, after: updated, logged_changes } = edit;
        let reason = reason.and_then(non_empty_str);
        let message = reason.map(str::to_string).unwrap_or_else(|| {
            format!("accepted agent scheduler task board command {}", command_key(command))
        });
        let event = self.append_audit_event(
            project_path,
            &updated,
            event_kind,
            from_status_key.clone(),
            to_status_key.clone(),
            &message,
            command,
            now_ms,
        )?;
        let records_field_changes = matches!(
            command,
            AgentSchedulerCommandKindDto::UpdateMetadata
                | AgentSchedulerCommandKindDto::UpdateDetails
                | AgentSchedulerCommandKindDto::SetAssignee
        );
        let status_changed = from_status_key != to_status_key;
        let has_unlogged_edit = !logged_changes && before.metadata != updated.metadata;
        if !records_field_changes || status_changed || (has_unlogged_edit && reason.is_some()) {
            self.append_audit_log(
                project_path,
                &updated,
                (records_field_changes && !status_changed).then_some(before.status),
                from_status_key.or_else(|| Some(task_board_status_key(&before))),
                to_status_key.or_else(|| Some(task_board_status_key(&updated))),
                message,
                now_ms,
            )?;
        }
        Ok(AgentTaskBoardWriteOutcome { task: updated, event })
    }

    fn append_audit_event(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &StoredAgentTask,
        kind: AgentEventKind,
        from_status_key: Option<String>,
        to_status_key: Option<String>,
        message: impl Into<String>,
        command: AgentSchedulerCommandKindDto,
        now_ms: TimestampMs,
    ) -> Result<StoredAgentEvent> {
        let message = message.into();
        self.store.append_event(
            project_path,
            AppendAgentEventRequest {
                task_id: Some(task.id.clone()),
                run_id: None,
                worker_id: task.assigned_to.clone(),
                team_id: task.team_id.clone(),
                kind,
                from_status: None,
                to_status: Some(task.status),
                from_status_key,
                to_status_key,
                message,
                payload: json!({
                    "command": command_key(command),
                    "task_id": task.id.as_str(),
                    "status_key": task_board_status_key(task),
                }),
                created_at_ms: now_ms,
            },
        )
    }

    fn append_audit_log(
        &self,
        project_path: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &StoredAgentTask,
        from_status: Option<AgentTaskStatus>,
        from_status_key: Option<String>,
        to_status_key: Option<String>,
        message: impl Into<String>,
        now_ms: TimestampMs,
    ) -> Result<()> {
        self.store.append_task_log(
            project_path,
            AppendAgentTaskLogRequest {
                task_id: task.id.clone(),
                run_id: None,
                timestamp_ms: now_ms,
                from_status,
                to_status: Some(task.status),
                from_status_key,
                to_status_key,
                message: message.into(),
            },
        )?;
        Ok(())
    }
}

pub fn apply_workflow_status(
    workflow: &TaskPoolWorkflowSnapshotDto,
    key: &str,
    metadata: &mut Map<String, Value>,
) -> Result<AgentTaskStatus> {
    let bridge = crate::lifecycle_bridge::LifecycleBridge::new(workflow);
    let projection = bridge.resolve_status(key)?;
    let mut handoff = bridge.step(key)?.handoff.clone();
    let revision = metadata.get(STEP_ENTRY_REVISION_KEY).and_then(Value::as_u64).unwrap_or(0)
        .checked_add(1).context("step revision exhausted")?;
    clear_workflow_step_metadata(metadata);
    clear_task_execution_routing(metadata);
    metadata.extend(bridge.projection_metadata(key)?);
    metadata.insert(STEP_ENTRY_REVISION_KEY.into(), json!(revision));

    match &mut handoff {
        TaskPoolWorkflowStepHandoffDto::KeepAssignee => {},
        TaskPoolWorkflowStepHandoffDto::Member { member_id } => {
            metadata.insert("assignee".into(), json!(member_id));
        },
        TaskPoolWorkflowStepHandoffDto::Agent { agent_id, instructions, completion_status_key, .. } => {
            metadata.insert("assignee".into(), json!(agent_id));
            metadata.insert("agent".into(), json!(agent_id));
            metadata.insert(detail::REPLY_PROFILE_KEY.into(), json!(agent_id));
            metadata.insert(STEP_INSTRUCTIONS_KEY.into(), json!(instructions));
            *completion_status_key = workflow.completion_status_key(key).map(str::to_owned);
            metadata.insert(WORKFLOW_STEP_EXECUTION_KEY.into(), serde_json::to_value(WorkflowStepExecution {
                entry_revision: revision,
                status_key: key.to_owned(),
                handoff,
            })?);
        },
    }
    Ok(projection.runtime_status)
}


pub(super) fn apply_metadata_patch(
    metadata: &mut Map<String, Value>,
    patch: AgentSchedulerTaskMetadataPatchDto,
    now_ms: TimestampMs,
) -> Result<()> {
    if let Some(status_key) = patch.status_key {
        set_metadata_string(metadata, "task_board.status_key", Some(status_key))?;
    }
    set_metadata_u32(metadata, "priority", patch.priority);
    set_metadata_i64(metadata, "order_no", patch.order_no);
    let routing_changed = [
        ("model", patch.model.as_deref()),
        ("agent", patch.agent.as_deref()),
        ("acp_agent", patch.acp_agent.as_deref()),
    ].into_iter().any(|(key, next)| {
        next.is_some_and(|value| metadata.get(key).and_then(Value::as_str) != Some(value))
    });
    set_metadata_string(metadata, "model", patch.model)?;
    set_metadata_string(metadata, "agent", patch.agent)?;
    set_metadata_string(metadata, "acp_agent", patch.acp_agent)?;
    set_reasoning_effort(metadata, patch.reasoning_effort)?;
    match patch.acp_native_selection {
        Some(Some(selection)) => {
            metadata.insert("acp_native_selection".into(), json!(selection));
        }
        Some(None) => { metadata.remove("acp_native_selection"); }
        None if routing_changed => { metadata.remove("acp_native_selection"); }
        None => {
            anyhow::ensure!(patch.reasoning_effort.is_none() || !metadata.contains_key("acp_native_selection"),
                "native selection cannot use client reasoning effort");
        }
    }
    if routing_changed || metadata.contains_key("acp_native_selection") {
        crate::runner::local::native_selection_from_metadata(metadata)?;
    }
    if let Some(prompt) = patch.prompt {
        anyhow::ensure!(!prompt.trim().is_empty(), "prompt must not be empty");
        metadata.insert("prompt".into(), json!(prompt));
    }
    set_metadata_string(metadata, "last_error", patch.last_error)?;
    set_metadata_string(metadata, "pause_reason", patch.pause_reason)?;
    set_metadata_string(metadata, "merge_source_branch", patch.merge_source_branch)?;
    set_metadata_string(metadata, "merge_target_branch", patch.merge_target_branch)?;
    set_metadata_string(metadata, "selected_worktree_path", patch.selected_worktree_path)?;
    set_metadata_string(metadata, "selected_worktree_slot_id", patch.selected_worktree_slot_id)?;
    set_metadata_string(metadata, "selected_worktree_branch", patch.selected_worktree_branch)?;
    set_metadata_string(metadata, "task_board.workflow_id", patch.workflow_id)?;
    if let Some(category) = patch.status_category {
        metadata.insert("task_board.status_category".to_string(), json!(status_category_key(category)));
    }
    if let Some(merge) = patch.metadata_merge {
        let Value::Object(merge) = merge else {
            bail!("metadata_merge must be a JSON object");
        };
        for (key, value) in merge {
            detail::validate_metadata_key(&key)?;
            if key.starts_with("task_board.") || (EXECUTION_ROUTING_KEYS.contains(&key.as_str()) || key == "assignee") {
                bail!("workflow execution metadata requires a dedicated command");
            }
            if key == TASK_LABEL_IDS_METADATA_KEY {
                bail!("use label_ids to update task labels");
            }
            if key == TASK_PROPERTY_VALUES_METADATA_KEY {
                bail!("use property_changes to update task properties");
            }
            metadata.insert(key, value);
        }
    }
    for key in patch.metadata_remove_keys {
        detail::validate_metadata_key(&key)?;
        if key.starts_with("task_board.") || (EXECUTION_ROUTING_KEYS.contains(&key.as_str()) || key == "assignee") {
            bail!("workflow execution metadata requires a dedicated command");
        }
        if key == TASK_LABEL_IDS_METADATA_KEY {
            bail!("use label_ids to clear task labels");
        }
        if key == TASK_PROPERTY_VALUES_METADATA_KEY {
            bail!("use property_changes to clear task properties");
        }
        metadata.remove(&key);
    }
    if let Some(task_type) = patch.task_type {
        set_task_type(metadata, task_type);
    }
    if let Some(title_color) = patch.title_color {
        match title_color {
            AgentSchedulerTaskTitleColorChange::Set(color) => {
                metadata.insert(TASK_TITLE_COLOR_METADATA_KEY.to_owned(), json!(color));
            }
            AgentSchedulerTaskTitleColorChange::Clear => {
                metadata.remove(TASK_TITLE_COLOR_METADATA_KEY);
            }
        }
    }
    if let Some(resolution) = patch.resolution.or_else(|| patch.resolved.map(Into::into)) {
        set_task_resolution(metadata, resolution, now_ms);
    }
    if let Some(ids) = patch.label_ids {
        metadata.insert(TASK_LABEL_IDS_METADATA_KEY.to_owned(), json!(ids));
    }
    if let Some(ids) = patch.module_ids {
        metadata.insert(TASK_MODULE_IDS_METADATA_KEY.to_owned(), json!(ids));
    }
    Ok(())
}

pub(crate) fn set_task_type(metadata: &mut Map<String, Value>, task_type: AgentSchedulerTaskType) {
    metadata.insert(TASK_TYPE_METADATA_KEY.to_owned(), json!(task_type));
}

pub(crate) fn set_task_resolution(
    metadata: &mut Map<String, Value>,
    resolution: AgentSchedulerTaskResolution,
    now_ms: TimestampMs,
) {
    let resolved = resolution == AgentSchedulerTaskResolution::Resolved;
    metadata.insert(TASK_RESOLUTION_METADATA_KEY.to_owned(), json!(resolution));
    let previous = metadata.insert(TASK_RESOLVED_METADATA_KEY.to_owned(), json!(resolved));
    if !resolved {
        metadata.remove(TASK_RESOLVED_AT_METADATA_KEY);
    } else if previous.as_ref().and_then(Value::as_bool) != Some(true) {
        metadata.insert(TASK_RESOLVED_AT_METADATA_KEY.to_owned(), json!(now_ms.0));
    }
}

pub(crate) fn mark_task_archived(metadata: &mut Map<String, Value>, now_ms: TimestampMs) {
    metadata.insert("task_board.archived".to_owned(), json!(true));
    metadata.entry("task_board.archived_at_ms").or_insert(json!(now_ms.0));
}

pub fn task_is_archived(task: &StoredAgentTask) -> bool {
    task.status == AgentTaskStatus::Archived || metadata_bool(&task.metadata, "task_board.archived")
}

pub fn legacy_archive_workflow_status(task: &StoredAgentTask) -> Option<(AgentTaskStatus, String)> {
    if task.status != AgentTaskStatus::Archived {
        return None;
    }
    let status = task.metadata.get("task_board.previous_agent_status")
        .and_then(Value::as_str)
        .and_then(|value| AgentTaskStatus::parse(value).ok())
        .filter(|status| *status != AgentTaskStatus::Archived)
        .unwrap_or(AgentTaskStatus::Queued);
    let key = task.metadata.get("task_board.previous_status_key")
        .and_then(Value::as_str)
        .and_then(non_empty_str)
        .filter(|key| *key != "archived")
        .unwrap_or_else(|| legacy_task_board_status_key(status));
    Some((status, key.to_owned()))
}

pub(super) fn new_task_from_legacy_import(
    legacy: AgentSchedulerLegacyTaskImportDto,
    workflow: Option<&TaskPoolWorkflowSnapshotDto>,
) -> Result<NewAgentTask> {
    let task_id = TaskId::new(legacy.task_id.as_ref().to_string())?;
    let mut metadata = object_metadata(legacy.metadata)?;
    anyhow::ensure!(!metadata.contains_key("acp_native_selection"),
        "use the typed acp_native_selection field");
    metadata.remove(detail::COLLABORATION_KEY);
    metadata.remove(detail::CREATOR_KEY);
    metadata.remove(detail::REPLY_PROFILE_KEY);
    clear_workflow_step_metadata(&mut metadata);
    clear_task_execution_routing(&mut metadata);
    metadata.remove(TASK_RESOLVED_AT_METADATA_KEY);
    let selection = legacy.acp_native_selection.flatten();
    if let Some(selection) = &selection {
        vw_api_agent_scheduler::validate_task_native_selection(
            selection, Some(&legacy.model), legacy.acp_agent.as_deref(), legacy.reasoning_effort.is_some(),
        ).map_err(anyhow::Error::msg)?;
    }
    if workflow.is_none() && legacy.workflow_id.is_none()
        && legacy.model == vw_api_agent_scheduler::TASK_MODEL_ACP_NATIVE
    {
        metadata.insert("model".into(), json!(legacy.model));
        set_metadata_string(&mut metadata, "acp_agent", legacy.acp_agent)?;
        set_metadata_string(&mut metadata, "agent", legacy.agent)?;
        if let Some(selection) = selection {
            metadata.insert("acp_native_selection".into(), json!(selection));
        }
        crate::runner::local::native_selection_from_metadata(&metadata)?;
    }
    metadata.insert("priority".to_string(), json!(legacy.priority));
    metadata.insert("order_no".to_string(), json!(legacy.order_no));
    if let Some(workflow_id) =
        legacy.workflow_id.or_else(|| workflow.map(|workflow| workflow.id.clone()))
    {
        set_metadata_string(&mut metadata, "task_board.workflow_id", Some(workflow_id))?;
    }
    if let Some(status_key) = legacy.status_key {
        let workflow_id = metadata.get("task_board.workflow_id").and_then(Value::as_str);
        let status_key = TaskPoolStatus::canonical_status_key(&status_key, workflow_id);
        set_metadata_string(&mut metadata, "task_board.status_key", Some(status_key.to_string()))?;
    }
    if !legacy.prompt.trim().is_empty() {
        metadata.insert("prompt".to_string(), json!(legacy.prompt));
    }
    let legacy_updated_at = legacy.updated_at_ms.unwrap_or(legacy.created_at_ms);
    metadata.insert("task_board.legacy_updated_at_ms".into(), json!(legacy_updated_at.0));
    let status = legacy
        .status
        .map(task_status_from_dto)
        .or_else(|| {
            metadata
                .get("task_board.status_key")
                .and_then(Value::as_str)
                .and_then(agent_status_from_status_key)
        })
        .unwrap_or(AgentTaskStatus::Queued);
    Ok(NewAgentTask {
        id: task_id.clone(),
        title: required_text(legacy.title, "task title")?,
        kind: AgentTaskKind::Finite,
        status,
        spec_uri: format!("shared/tasks/{}/spec.md", task_id.as_str()),
        meta_uri: format!("shared/tasks/{}/meta.json", task_id.as_str()),
        assigned_to: None,
        team_id: None,
        room_id: None,
        project_room_id: None,
        delegated_to_team: None,
        schedule: None,
        timezone: None,
        next_scheduled_at: None,
        last_executed_at: None,
        dag: Vec::new(),
        metadata: Value::Object(metadata),
        created_at_ms: legacy.created_at_ms,
    })
}

pub fn task_board_status_key(task: &StoredAgentTask) -> String {
    task_board_status_key_for(task.status, &task.metadata)
}

pub(crate) fn task_board_status_key_for(status: AgentTaskStatus, metadata: &Value) -> String {
    let status_key = metadata
        .get("task_board.status_key")
        .and_then(Value::as_str)
        .and_then(non_empty_str)
        .or_else(|| task_board_status_key_from_map(status, metadata))
        .unwrap_or_else(|| legacy_task_board_status_key(status));
    let workflow_id = metadata.get("task_board.workflow_id").and_then(Value::as_str);
    TaskPoolStatus::canonical_status_key(status_key, workflow_id).to_string()
}

fn task_board_status_key_from_map(status: AgentTaskStatus, metadata: &Value) -> Option<&str> {
    let status_key_map = metadata.get("task_board.status_key_map").and_then(Value::as_object)?;
    status_key_map
        .get(status.as_str())
        .and_then(Value::as_str)
        .and_then(non_empty_str)
}

fn legacy_task_board_status_key(status: AgentTaskStatus) -> &'static str {
    crate::engine::dispatch::legacy_dispatch_status_key(status)
}

fn agent_status_from_status_key(status_key: &str) -> Option<AgentTaskStatus> {
    match status_key {
        "pool" | "draft" => Some(AgentTaskStatus::Draft),
        "pending" | "queued" => Some(AgentTaskStatus::Queued),
        "assigned" => Some(AgentTaskStatus::Assigned),
        "running" | "active" => Some(AgentTaskStatus::Running),
        "failed" => Some(AgentTaskStatus::Failed),
        "paused" => Some(AgentTaskStatus::Paused),
        "code_complete" | "submitted" | "review_ready" => Some(AgentTaskStatus::Submitted),
        "completed" | "done" => Some(AgentTaskStatus::Completed),
        "archived" => Some(AgentTaskStatus::Archived),
        _ => None,
    }
}

fn task_status_from_dto(status: AgentTaskStatusDto) -> AgentTaskStatus {
    match status {
        AgentTaskStatusDto::Draft => AgentTaskStatus::Draft,
        AgentTaskStatusDto::Queued => AgentTaskStatus::Queued,
        AgentTaskStatusDto::Assigned => AgentTaskStatus::Assigned,
        AgentTaskStatusDto::Dispatched => AgentTaskStatus::Dispatched,
        AgentTaskStatusDto::Acknowledged => AgentTaskStatus::Acknowledged,
        AgentTaskStatusDto::Active => AgentTaskStatus::Active,
        AgentTaskStatusDto::Running => AgentTaskStatus::Running,
        AgentTaskStatusDto::Submitted => AgentTaskStatus::Submitted,
        AgentTaskStatusDto::Revision => AgentTaskStatus::Revision,
        AgentTaskStatusDto::Blocked => AgentTaskStatus::Blocked,
        AgentTaskStatusDto::Paused => AgentTaskStatus::Paused,
        AgentTaskStatusDto::Completed => AgentTaskStatus::Completed,
        AgentTaskStatusDto::Failed => AgentTaskStatus::Failed,
        AgentTaskStatusDto::Cancelled => AgentTaskStatus::Cancelled,
        AgentTaskStatusDto::Archived => AgentTaskStatus::Archived,
    }
}

fn command_key(command: AgentSchedulerCommandKindDto) -> &'static str {
    match command {
        AgentSchedulerCommandKindDto::Start => "start",
        AgentSchedulerCommandKindDto::Retry => "retry",
        AgentSchedulerCommandKindDto::Pause => "pause",
        AgentSchedulerCommandKindDto::Resume => "resume",
        AgentSchedulerCommandKindDto::Cancel => "cancel",
        AgentSchedulerCommandKindDto::Archive => "archive",
        AgentSchedulerCommandKindDto::Promote => "promote",
        AgentSchedulerCommandKindDto::Merge => "merge",
        AgentSchedulerCommandKindDto::Move => "move",
        AgentSchedulerCommandKindDto::UpdateMetadata => "update_metadata",
        AgentSchedulerCommandKindDto::SetAssignee => "set_assignee",
        AgentSchedulerCommandKindDto::UpdateDetails => "update_details",
        AgentSchedulerCommandKindDto::SoftDelete => "soft_delete",
        AgentSchedulerCommandKindDto::Restore => "restore",
        AgentSchedulerCommandKindDto::ImportLegacyTask => "import_legacy_task",
    }
}

fn object_metadata(value: Value) -> Result<Map<String, Value>> {
    match value {
        Value::Object(map) => Ok(map),
        Value::Null => Ok(Map::new()),
        _ => bail!("task metadata must be a JSON object"),
    }
}

fn set_metadata_string(
    metadata: &mut Map<String, Value>,
    key: &str,
    value: Option<String>,
) -> Result<()> {
    if let Some(value) = optional_required_text(value, key)? {
        metadata.insert(key.to_string(), json!(value));
    }
    Ok(())
}

fn set_reasoning_effort(
    metadata: &mut Map<String, Value>,
    reasoning_effort: Option<ReasoningEffortDto>,
) -> Result<()> {
    if let Some(reasoning_effort) = reasoning_effort {
        metadata.insert(
            "reasoning_effort".to_string(),
            serde_json::to_value(reasoning_effort).context("serialize reasoning_effort")?,
        );
    }
    Ok(())
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) use crate::runner::local::reasoning_effort_from_metadata;

fn set_metadata_u32(metadata: &mut Map<String, Value>, key: &str, value: Option<u32>) {
    if let Some(value) = value {
        metadata.insert(key.to_string(), json!(value));
    }
}

fn set_metadata_i64(metadata: &mut Map<String, Value>, key: &str, value: Option<i64>) {
    if let Some(value) = value {
        metadata.insert(key.to_string(), json!(value));
    }
}

fn clear_selected_worktree_metadata(metadata: &mut Map<String, Value>) {
    metadata.remove("selected_worktree_path");
    metadata.remove("selected_worktree_slot_id");
    metadata.remove("selected_worktree_branch");
}

fn timestamp_field(value: &Value, key: &str) -> Option<TimestampMs> {
    value.get(key).and_then(Value::as_i64).map(TimestampMs)
}

fn required_text(value: String, field_name: &str) -> Result<String> {
    optional_required_text(Some(value), field_name)?
        .with_context(|| format!("{field_name} must not be empty"))
}

fn optional_required_text(value: Option<String>, field_name: &str) -> Result<Option<String>> {
    value
        .map(|value| {
            non_empty_str(&value)
                .map(str::to_string)
                .with_context(|| format!("{field_name} must not be empty"))
        })
        .transpose()
}

fn non_empty_str(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}
