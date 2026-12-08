use super::{
    AgentSchedulerStorageContext, AgentTaskBoardService, AgentTaskBoardUpdate, StoredAgentTask,
    TaskId, TimestampMs, object_metadata,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use vw_api_transport::ProjectScope;

use crate::store::{logs::task_detail_activity_log, tasks::AgentTaskBoardPropertyUpdate};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use vw_api_agent_scheduler::{
    AgentSchedulerSubtaskChange, AgentSchedulerTaskAgentCommentDto, AgentSchedulerTaskAgentTurnDto,
    AgentSchedulerTaskAgentTurnStatus,
    AgentSchedulerTaskAttachmentDto, AgentSchedulerTaskCollaborationDto, AgentSchedulerTaskCommentDto,
    AgentSchedulerScope, AgentSchedulerTaskDetailActivity as Activity,
    AgentSchedulerTaskDetailChange, AgentSchedulerTaskDetailDto,
    AgentSchedulerTaskIssueLink, AgentSchedulerTaskReactionDto,
    AgentSchedulerTaskReplyExecutionDto, AgentSchedulerTaskReplyOptions, AgentSchedulerTaskType, MAX_TASK_ATTACHMENTS,
    TASK_REACTION_GROUPS, TASK_REPLY_PROFILE_PREFIX,
};
use vw_api_chat_identity::SessionAgentIdentity;

mod issue_links;
mod time_tracking;

pub const REPLY_PROFILE_KEY: &str = "task_board.reply_profile";
pub const COLLABORATION_KEY: &str = "task_board.collaboration";
pub const CREATOR_KEY: &str = "task_board.created_by";
pub const PARENT_TASK_KEY: &str = "task_board.parent_task_id";
pub const SUBTASK_PHASE_KEY: &str = "task_board.subtask_phase";
pub(crate) const DUPLICATE_OF_TASK_KEY: &str = "task_board.duplicate_of_task_id";
pub(crate) const REACTIONS_KEY: &str = "task_board.reactions";
pub(crate) const COMMENT_SOURCE_KEY: &str = "task_board.comment_source";
const MAX_REACTIONS: usize = 1000;
const MAX_COMMENTS: usize = 1000;
type ReactionActors = BTreeMap<String, BTreeSet<String>>;

#[derive(Default, serde::Deserialize, serde::Serialize)]
struct StoredCollaboration {
    #[serde(flatten)]
    detail: AgentSchedulerTaskCollaborationDto,
    // Reacting identities stay in storage. The detail API projects counts for the viewer.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    comment_reactions: BTreeMap<String, ReactionActors>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    reply_executions: BTreeMap<String, TaskReplyExecution>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct TaskReplyExecution {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
    pub options: AgentSchedulerTaskReplyOptions,
}

impl TaskReplyExecution {
    fn matches_selection(&self, requested: &AgentSchedulerTaskReplyOptions) -> bool {
        use vw_api_acp_model::acp_model_source::AcpModelSource;
        let source = self.options.acp_model_source.unwrap_or(AcpModelSource::SessionModel);
        requested.acp_model_source.is_none_or(|selected| selected == source)
            && requested.model.as_ref().is_none_or(|model| self.options.model.as_ref() == Some(model))
            && requested.reasoning_effort.is_none_or(|level| self.options.reasoning_effort == Some(level))
            && requested.tool_ids.as_ref().is_none_or(|ids| self.options.tool_ids.as_ref() == Some(ids))
            && requested.skill_ids.as_ref().is_none_or(|ids| self.options.skill_ids.as_ref() == Some(ids))
            && requested.mcp_tool_ids.as_ref().is_none_or(|ids| self.options.mcp_tool_ids.as_ref() == Some(ids))
    }
}

pub struct PendingTaskReply {
    pub turn: AgentSchedulerTaskAgentTurnDto,
    pub execution: TaskReplyExecution,
}

pub struct TaskReplyTrace {
    pub execution: AgentSchedulerTaskReplyExecutionDto,
    pub agent_binding: Option<SessionAgentIdentity>,
}

pub fn task_reply_executions(task: &StoredAgentTask) -> Result<BTreeMap<String, TaskReplyExecution>> {
    Ok(read_collaboration(task.metadata.get(COLLABORATION_KEY))?.reply_executions)
}

/// New result comments refer to their request by stable ID. Older turns keep the
/// response on the turn itself.
pub fn task_reply_responses(task: &StoredAgentTask) -> std::collections::HashMap<&str, &str> {
    task.metadata[COLLABORATION_KEY]["comments"].as_array().into_iter().flatten()
        .filter_map(|comment| {
            if comment["deleted"].as_bool() == Some(true) {
                return None;
            }
            Some((
                comment["agent_comment"]["trigger_comment_id"].as_str()?,
                comment["body"].as_str()?,
            ))
        })
        .collect()
}

pub(super) fn validate_metadata_key(key: &str) -> Result<()> {
    ensure!(
        !matches!(
            key,
            COLLABORATION_KEY
                | CREATOR_KEY
                | PARENT_TASK_KEY
                | SUBTASK_PHASE_KEY
                | DUPLICATE_OF_TASK_KEY
                | REACTIONS_KEY
                | COMMENT_SOURCE_KEY
                | vw_api_agent_scheduler::TASK_BOARD_CREATE_DETAILS_METADATA_KEY
                | vw_api_agent_scheduler::TASK_TITLE_COLOR_METADATA_KEY
                | vw_api_agent_scheduler::TASK_TYPE_METADATA_KEY
        ),
        "reserved task detail metadata key"
    );
    Ok(())
}

pub(super) fn apply_catalog_changes(
    metadata: &serde_json::Map<String, Value>,
    key: &str,
    changes: impl IntoIterator<Item = (String, bool)>,
) -> Vec<String> {
    let mut ids = metadata.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.as_str().map(str::to_owned))
        .collect::<Vec<_>>();
    for (id, selected) in changes {
        if selected {
            ids.push(id);
        } else {
            ids.retain(|existing| existing != &id);
        }
    }
    ids
}

pub(super) fn apply_release_selection(
    metadata: &mut serde_json::Map<String, Value>,
    key: &str,
    selection: vw_api_agent_scheduler::AgentSchedulerTaskReleaseSelection,
    releases: &[vw_api_agent_scheduler::AgentSchedulerTaskReleaseDto],
) -> Result<()> {
    use vw_api_agent_scheduler::AgentSchedulerTaskReleaseSelection as Selection;
    let ids = match selection {
        Selection::Set { release_id, selected } => {
            let ids = apply_catalog_changes(metadata, key, [(release_id, selected)]);
            if selected {
                crate::store::tasks::validate_task_release_ids(ids, releases, metadata.get(key))?
            } else {
                ids
            }
        }
        Selection::Clear => Vec::new(),
    };
    metadata.insert(key.to_owned(), json!(ids));
    Ok(())
}

impl AgentTaskBoardService<'_> {
    pub fn change_subtask(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        parent: &TaskId,
        id: &TaskId,
        change: AgentSchedulerSubtaskChange,
        now: TimestampMs,
    ) -> Result<bool> {
        use AgentSchedulerSubtaskChange as Change;
        use vw_api_agent_scheduler::{
            AgentSchedulerTaskReleaseSelection, TASK_AFFECTED_VERSION_IDS_METADATA_KEY,
            TASK_LABEL_IDS_METADATA_KEY, TASK_MODULE_IDS_METADATA_KEY, TASK_RELEASE_IDS_METADATA_KEY,
        };

        let labels = if matches!(&change, Change::Label { .. }) {
            self.store.load_task_labels(context)?
        } else {
            Vec::new()
        };
        let modules = if matches!(&change, Change::Module { .. }) {
            self.store.load_task_modules(context)?
        } else {
            Vec::new()
        };
        let releases = if matches!(&change, Change::Release { selected: true, .. } | Change::AffectedVersion { selected: true, .. }) {
            self.store.load_task_releases(context)?
        } else {
            Vec::new()
        };
        let properties = match &change {
            Change::Property { field_id, value } => [(field_id.clone(), value.clone())].into(),
            _ => BTreeMap::new(),
        };
        let edit = self.store.edit_task_board_task_with_lookup(context, id, properties, |task, load_task| {
            if matches!(&change, Change::Resolved { .. } | Change::Resolution { .. }) {
                ensure_subtask_membership(task, parent)?;
            } else {
                ensure_current_subtask(task, parent)?;
            }
            let mut metadata = object_metadata(task.metadata.clone())?;
            let detail_change = match change {
                Change::TaskType { task_type } => {
                    super::set_task_type(&mut metadata, task_type);
                    None
                }
                Change::Priority { priority } => Some(AgentSchedulerTaskDetailChange::SetPriority { priority }),
                Change::Assignee { assignee } => Some(AgentSchedulerTaskDetailChange::SetAssignee { assignee }),
                Change::StartDate { date } => Some(AgentSchedulerTaskDetailChange::SetStartDate { date }),
                Change::DueDate { date } => Some(AgentSchedulerTaskDetailChange::SetDueDate { date }),
                Change::Parent { parent_task_id } => Some(AgentSchedulerTaskDetailChange::SetParent { parent_task_id }),
                Change::Property { .. } => None,
                Change::Label { label_id, selected } => {
                    let ids = apply_catalog_changes(&metadata, TASK_LABEL_IDS_METADATA_KEY, [(label_id, selected)]);
                    let ids = crate::store::tasks::validate_task_label_ids(ids, &labels, &task.metadata)?;
                    metadata.insert(TASK_LABEL_IDS_METADATA_KEY.to_owned(), json!(ids));
                    None
                }
                Change::Module { module_id, selected } => {
                    let ids = apply_catalog_changes(&metadata, TASK_MODULE_IDS_METADATA_KEY, [(module_id, selected)]);
                    let ids = crate::store::tasks::validate_task_module_ids(ids, &modules, &task.metadata)?;
                    metadata.insert(TASK_MODULE_IDS_METADATA_KEY.to_owned(), json!(ids));
                    None
                }
                Change::Release { ref release_id, selected }
                | Change::AffectedVersion { ref release_id, selected } => {
                    let key = if matches!(change, Change::AffectedVersion { .. }) {
                        TASK_AFFECTED_VERSION_IDS_METADATA_KEY
                    } else {
                        TASK_RELEASE_IDS_METADATA_KEY
                    };
                    apply_release_selection(
                        &mut metadata, key,
                        AgentSchedulerTaskReleaseSelection::Set { release_id: release_id.clone(), selected },
                        &releases,
                    )?;
                    None
                }
                Change::Resolved { resolved } => {
                    super::set_task_resolution(&mut metadata, resolved.into(), now);
                    None
                }
                Change::Resolution { resolution } => {
                    super::set_task_resolution(&mut metadata, resolution, now);
                    None
                }
                Change::Status { .. } | Change::Archive | Change::Restore | Change::Delete => bail!("task command required"),
            };
            if let Some(change) = detail_change {
                apply_change(&mut metadata, "", change, None, now, id, load_task)?;
            }
            Ok(AgentTaskBoardUpdate {
                title: None,
                status: None,
                metadata: Value::Object(metadata),
                updated_at_ms: TimestampMs(now.0.max(task.updated_at_ms.0)),
            })
        })?.context("task not found")?;
        Ok(subtask_phase(&edit.before.metadata).is_some()
            && parent_task_id(&edit.before.metadata) != parent_task_id(&edit.after.metadata))
    }

    pub fn task_detail(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        id: &TaskId,
    ) -> Result<Option<AgentSchedulerTaskDetailDto>> {
        let task = self.store.load_task(context, id)?.filter(|task| !deleted(task));
        task.as_ref().map(|task| self.project_detail(context, task)).transpose()
    }

    pub fn change_task_detail(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        id: &TaskId,
        author: &str,
        mut change: AgentSchedulerTaskDetailChange,
        agent_turn: Option<PendingTaskReply>,
        now: TimestampMs,
    ) -> Result<Option<(AgentSchedulerTaskDetailDto, bool)>> {
        if let AgentSchedulerTaskDetailChange::DeleteAttachment { id: attachment } = &change {
            ensure!(
                !attachment.is_empty()
                    && attachment.len() <= 80
                    && attachment.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-'),
                "invalid attachment ID"
            );
            let Some(task) = self.store.load_task(context, id)?.filter(|task| !deleted(task)) else {
                return Ok(None);
            };
            ensure!(
                task.metadata.get("task_board.archived").and_then(Value::as_bool) != Some(true),
                "task has been archived"
            );
            self.store.delete_task_attachment(context, id, attachment, now)?;
            return Ok(self.task_detail(context, id)?.map(|detail| (detail, false)));
        }
        if let AgentSchedulerTaskDetailChange::Comment { file_ids, .. } = &change
            && !file_ids.is_empty()
        {
            ensure!(file_ids.len() <= MAX_TASK_ATTACHMENTS, "too many comment attachments");
            let mut available: HashSet<_> = self.store.list_task_attachments(context, id)?
                .into_iter()
                .map(|file| file.id)
                .collect();
            ensure!(
                file_ids.iter().all(|id| available.remove(id)),
                "invalid or duplicate attachment for this task"
            );
        }
        if let AgentSchedulerTaskDetailChange::EditComment { id: comment_id, body, .. } = &change
            && body.trim().is_empty()
            && let Some(detail) = self.task_detail(context, id)?
            && let Some(comment) = detail.collaboration.comments.iter().find(|comment| {
                comment.id == *comment_id && !comment.deleted && comment.author == author
            })
        {
            validate_comment_body(
                "",
                !comment.attachments.is_empty() || !comment.file_ids.is_empty(),
            )?;
        }
        let lookup_scope = match &mut change {
            AgentSchedulerTaskDetailChange::AddIssueLink {
                link: AgentSchedulerTaskIssueLink::Task { project_id, .. },
            }
            | AgentSchedulerTaskDetailChange::RemoveIssueLink {
                link: AgentSchedulerTaskIssueLink::Task { project_id, .. },
            } if project_id.is_some() => {
                let scope = context.storage_scope()?;
                let source = scope.project_scope();
                if project_id.as_ref() == Some(source.project_id()) {
                    *project_id = None;
                }
                project_id
                    .clone()
                    .map(|target| ProjectScope::new(source.tenant_scope().clone(), target))
                    .transpose()?
                    .map(AgentSchedulerScope::new)
            }
            _ => None,
        };
        let mut inserted = false;
        let changed = self.store.edit_task_board_task_with_property_update(
            context,
            id,
            AgentTaskBoardPropertyUpdate::Set(Default::default()),
            lookup_scope,
            |task, load_task| {
                ensure!(!deleted(task), "task has been deleted");
                if matches!(
                    &change,
                    AgentSchedulerTaskDetailChange::Comment { .. }
                        | AgentSchedulerTaskDetailChange::SetReaction { .. }
                        | AgentSchedulerTaskDetailChange::SetCommentReaction { .. }
                        | AgentSchedulerTaskDetailChange::EditComment { .. }
                        | AgentSchedulerTaskDetailChange::DeleteComment { .. }
                        | AgentSchedulerTaskDetailChange::SetThreadResolved { .. }
                        | AgentSchedulerTaskDetailChange::SetParent { .. }
                        | AgentSchedulerTaskDetailChange::SetSubtaskPhase { .. }
                        | AgentSchedulerTaskDetailChange::SetDuplicateOf { .. }
                        | AgentSchedulerTaskDetailChange::AddIssueLink { .. }
                        | AgentSchedulerTaskDetailChange::RemoveIssueLink { .. }
                        | AgentSchedulerTaskDetailChange::SetTimeTracking { .. }
                        | AgentSchedulerTaskDetailChange::SaveWorkLog { .. }
                ) {
                    ensure!(
                        task.metadata.get("task_board.archived").and_then(Value::as_bool)
                            != Some(true),
                        "task has been archived"
                    );
                }
                if matches!(
                    &change,
                    AgentSchedulerTaskDetailChange::SetTimeTracking { .. }
                        | AgentSchedulerTaskDetailChange::SaveWorkLog { .. }
                ) {
                    ensure!(
                        task.status != crate::state_machine::AgentTaskStatus::Archived,
                        "task has been archived"
                    );
                }
                if let AgentSchedulerTaskDetailChange::SetSubtaskPhase { phase } = &change {
                    ensure!(
                        parent_task_id(&task.metadata).is_some(),
                        "only subtasks have phases"
                    );
                    if *phase != subtask_phase(&task.metadata) {
                        ensure!(
                            task.kind == crate::state_machine::AgentTaskKind::Finite,
                            "only finite subtasks have phases"
                        );
                        ensure!(
                            !crate::store::runs::task_status_allows_run(task.status),
                            "the phase of a running subtask cannot be changed"
                        );
                    }
                }
                let deleting_work_log =
                    matches!(&change, AgentSchedulerTaskDetailChange::DeleteWorkLog { .. });
                let mut metadata = object_metadata(task.metadata.clone())?;
                let activity = apply_change(
                    &mut metadata,
                    author,
                    change,
                    agent_turn,
                    now,
                    &task.id,
                    load_task,
                )?;
                inserted = matches!(&activity, Some(Activity::CommentPosted { .. }));
                let activity = activity.map(|activity| {
                    task_detail_activity_log(author, task.id.clone(), now, activity)
                });
                let metadata = Value::Object(metadata);
                let updated_at_ms = if deleting_work_log && metadata == task.metadata {
                    task.updated_at_ms
                } else {
                    TimestampMs(now.0.max(task.updated_at_ms.0))
                };
                Ok((
                    AgentTaskBoardUpdate { title: None, status: None, metadata, updated_at_ms },
                    activity,
                ))
            },
        )?;
        changed
            .as_ref()
            .map(|edit| Ok((self.project_detail(context, &edit.after)?, inserted)))
            .transpose()
    }

    fn project_detail(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &StoredAgentTask,
    ) -> Result<AgentSchedulerTaskDetailDto> {
        let child_task_ids = self.store.list_child_task_ids(context, &task.id)?;
        let scope = context.storage_scope()?;
        let attachments = self.store.list_task_attachments(context, &task.id)?;
        use vw_api_task::TaskPoolWorkflowStepHandoffDto;

        let step = match crate::task_board::workflow_step_execution(task)? {
            Some(entry) => Some(entry.handoff),
            None if crate::task_board::has_workflow_entry(task) => {
                let workflow = crate::engine::dispatch::load_dispatch_workflow(self.store, context)?;
                crate::lifecycle_bridge::LifecycleBridge::new(&workflow)
                    .step(&crate::engine::dispatch::dispatch_status_key(task))
                    .ok()
                    .map(|step| step.handoff.clone())
            }
            None => None,
        };
        let step_agent = match step {
            Some(TaskPoolWorkflowStepHandoffDto::Agent { agent_id, .. }) => Some(agent_id),
            _ => None,
        };
        project_detail(task, child_task_ids, attachments, scope.project_scope().user_id().as_ref(), step_agent)
    }

    pub(crate) fn record_run_work_log(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        id: &TaskId,
        run_id: &crate::domain::RunId,
        timing: &session_port::chat_stream::SchedulerLlmTiming,
        now: TimestampMs,
    ) -> Result<()> {
        ensure!(
            self.store.load_run(context, run_id)?.is_some_and(|run| &run.task_id == id),
            "AI work log run does not belong to the task"
        );
        self.store.edit_task_board_task_with_property_update(
            context,
            id,
            AgentTaskBoardPropertyUpdate::Set(Default::default()),
            None,
            |task, _| {
                let mut update = AgentTaskBoardUpdate {
                    title: None,
                    status: None,
                    metadata: task.metadata.clone(),
                    updated_at_ms: task.updated_at_ms,
                };
                if deleted(task) {
                    return Ok((update, None));
                }
                let mut metadata = object_metadata(update.metadata)?;
                let mut stored = read_collaboration(metadata.get(COLLABORATION_KEY))?;
                let log_id = time_tracking::record_run_work_log(
                    &mut stored.detail.time_tracking, run_id, timing, now,
                )?;
                let activity = if let Some(work_log_id) = log_id {
                    metadata.insert(COLLABORATION_KEY.to_owned(), serde_json::to_value(stored)?);
                    update.updated_at_ms = now.max(task.updated_at_ms);
                    let mut activity = task_detail_activity_log(
                        &timing.agent, task.id.clone(), now, Activity::WorkLogAdded { work_log_id },
                    );
                    activity.0.run_id = Some(run_id.clone());
                    Some(activity)
                } else {
                    None
                };
                update.metadata = Value::Object(metadata);
                Ok((update, activity))
            },
        )?;
        Ok(())
    }

    pub fn update_reply_turn(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        id: &TaskId,
        comment_id: &str,
        status: AgentSchedulerTaskAgentTurnStatus,
        response: String,
        trace: Option<TaskReplyTrace>,
        now: TimestampMs,
    ) -> Result<()> {
        self.store.edit_task_board_task_with_property_update(
            context,
            id,
            AgentTaskBoardPropertyUpdate::Set(Default::default()),
            None,
            |task, _| {
                let mut metadata = object_metadata(task.metadata.clone())?;
                let mut detail = read_collaboration(metadata.get(COLLABORATION_KEY))?;
                let comment = detail
                    .detail
                    .comments
                    .iter_mut()
                    .find(|comment| comment.id == comment_id)
                    .context("task reply comment not found")?;
                let turn = comment.agent_turn.as_mut().context("task reply turn not found")?;
                let was_active = matches!(
                    turn.status,
                    AgentSchedulerTaskAgentTurnStatus::Queued
                        | AgentSchedulerTaskAgentTurnStatus::Running
                );
                let activity = (was_active && turn.status != status).then(|| {
                    task_detail_activity_log(
                        turn.agent.strip_prefix(TASK_REPLY_PROFILE_PREFIX).unwrap_or(&turn.agent),
                        task.id.clone(),
                        now,
                        Activity::ReplyStatusChanged { status },
                    )
                });
                let publishes_result = turn.status == AgentSchedulerTaskAgentTurnStatus::Running
                    && status == AgentSchedulerTaskAgentTurnStatus::Completed
                    && !response.trim().is_empty();
                if turn.status == AgentSchedulerTaskAgentTurnStatus::Running
                    && let Some(execution) = trace.as_ref().map(|trace| &trace.execution)
                    && let Some(started_at_ms) = execution.started_at_ms
                    && match status {
                        AgentSchedulerTaskAgentTurnStatus::Completed => true,
                        AgentSchedulerTaskAgentTurnStatus::Stopped
                        | AgentSchedulerTaskAgentTurnStatus::Failed => !execution.steps.is_empty(),
                        _ => false,
                    }
                {
                    time_tracking::record_reply_work_log(
                        &mut detail.detail.time_tracking,
                        &comment.author,
                        comment_id,
                        started_at_ms,
                        execution.duration_ms,
                        now,
                    )?;
                }
                if was_active {
                    turn.status = status;
                    if let Some(trace) = trace {
                        turn.execution = Some(trace.execution);
                        if trace.agent_binding.is_some() {
                            turn.agent_binding = trace.agent_binding;
                        }
                    }
                }
                if publishes_result {
                    let agent = turn.agent.clone();
                    let agent_binding = turn.agent_binding.clone();
                    let reply_to = comment.reply_to.clone().unwrap_or_else(|| comment.id.clone());
                    turn.response.clear();
                    detail.detail.comments.push(AgentSchedulerTaskCommentDto {
                        id: format!("agent-reply-{}", uuid::Uuid::new_v4().simple()),
                        reply_to: Some(reply_to),
                        author: agent.strip_prefix(TASK_REPLY_PROFILE_PREFIX)
                            .unwrap_or(&agent)
                            .to_owned(),
                        agent_comment: Some(AgentSchedulerTaskAgentCommentDto {
                            agent,
                            trigger_comment_id: comment_id.to_owned(),
                            agent_binding,
                        }),
                        body: response,
                        created_at_ms: now,
                        attachments: Vec::new(),
                        file_ids: Vec::new(),
                        agent_turn: None,
                        resolved_at_ms: None,
                        edited_at_ms: None,
                        deleted: false,
                        can_manage: false,
                        reactions: Vec::new(),
                    });
                }
                metadata.insert(COLLABORATION_KEY.to_owned(), serde_json::to_value(detail)?);
                Ok((
                    AgentTaskBoardUpdate {
                        title: None,
                        status: None,
                        metadata: Value::Object(metadata),
                        updated_at_ms: task.updated_at_ms,
                    },
                    activity,
                ))
            },
        )?;
        Ok(())
    }
}

fn deleted(task: &StoredAgentTask) -> bool {
    task.metadata.get("task_board.deleted").and_then(Value::as_bool).unwrap_or(false)
}

pub(super) fn ensure_subtask_membership(task: &StoredAgentTask, parent: &TaskId) -> Result<()> {
    ensure!(
        parent_task_id(&task.metadata) == Some(parent.as_str()) && !deleted(task),
        "task is no longer an editable child of this parent"
    );
    Ok(())
}

pub(super) fn ensure_current_subtask(task: &StoredAgentTask, parent: &TaskId) -> Result<()> {
    ensure_subtask_membership(task, parent)?;
    ensure!(
        task.status != crate::state_machine::AgentTaskStatus::Archived
            && !super::metadata_bool(&task.metadata, "task_board.archived"),
        "task is no longer an editable child of this parent"
    );
    Ok(())
}

pub fn parent_task_id(metadata: &Value) -> Option<&str> {
    metadata
        .get(PARENT_TASK_KEY)
        .and_then(Value::as_str)
        .filter(|id| !id.trim().is_empty())
}

pub fn subtask_phase(metadata: &Value) -> Option<u16> {
    parent_task_id(metadata)?;
    metadata.get(SUBTASK_PHASE_KEY)?.as_u64()
        .and_then(|phase| u16::try_from(phase).ok()).filter(|phase| *phase > 0)
}

fn project_detail(
    task: &StoredAgentTask,
    child_task_ids: Vec<String>,
    attachments: Vec<AgentSchedulerTaskAttachmentDto>,
    viewer: &str,
    step_agent: Option<String>,
) -> Result<AgentSchedulerTaskDetailDto> {
    let StoredCollaboration { detail: mut collaboration, mut comment_reactions, reply_executions } =
        read_collaboration(task.metadata.get(COLLABORATION_KEY))?;
    for log in &mut collaboration.time_tracking.work_logs {
        log.can_manage = log.agent_run_id.is_none() && log.author == viewer;
    }
    let available: HashSet<_> = attachments.iter().map(|file| file.id.as_str()).collect();
    let mut reply_bindings = BTreeMap::new();
    for comment in &mut collaboration.comments {
        comment.can_manage = !comment.deleted && comment.agent_comment.is_none() && comment.author == viewer;
        if comment.deleted {
            comment.author.clear();
        }
        comment.file_ids.retain(|id| available.contains(id.as_str()));
        comment.reactions = project_reactions(
            comment_reactions.remove(&comment.id).unwrap_or_default(),
            viewer,
        );
        if let Some(turn) = &mut comment.agent_turn {
            let bound = reply_executions.get(&comment.id);
            let binding = turn
                .agent_binding
                .get_or_insert_with(|| reply_agent_identity(&turn.agent, bound));
            reply_bindings.insert(comment.id.clone(), binding.clone());
            // Older completed turns have a validated model selection but no model trace.
            if turn.status == AgentSchedulerTaskAgentTurnStatus::Completed
                && let Some(execution) = &mut turn.execution
                && execution.model.is_none()
            {
                execution.model = bound.and_then(|bound| bound.options.model.clone());
            }
        }
    }
    for result in collaboration
        .comments
        .iter_mut()
        .filter_map(|comment| comment.agent_comment.as_mut())
    {
        if result.agent_binding.is_none() {
            result.agent_binding = reply_bindings.get(&result.trigger_comment_id).cloned();
        }
    }
    Ok(AgentSchedulerTaskDetailDto {
        created_at_ms: task.created_at_ms,
        updated_at_ms: task.updated_at_ms,
        task_type: AgentSchedulerTaskType::from_metadata(&task.metadata),
        created_by: task.metadata.get(CREATOR_KEY).and_then(Value::as_str).map(str::to_owned),
        assignee: task
            .metadata
            .get("assignee")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| task.assigned_to.as_ref().map(|assignee| assignee.as_str().to_owned())),
        priority: task
            .metadata
            .get("priority")
            .and_then(Value::as_u64)
            .and_then(|priority| u32::try_from(priority).ok()),
        collaboration,
        reactions: project_reactions(read_reactions(task.metadata.get(REACTIONS_KEY))?, viewer),
        attachments,
        parent_task_id: parent_task_id(&task.metadata).map(str::to_owned),
        duplicate_of_task_id: task
            .metadata
            .get(DUPLICATE_OF_TASK_KEY)
            .and_then(Value::as_str)
            .map(str::to_owned),
        child_task_ids,
        subtask_phase: subtask_phase(&task.metadata),
        reply_agent: step_agent
            .or_else(|| crate::runner::local::execution_metadata_string(task, REPLY_PROFILE_KEY))
            .map(|profile| format!("{TASK_REPLY_PROFILE_PREFIX}{profile}"))
            .or_else(|| crate::runner::local::execution_acp_agent(task))
            .or_else(|| crate::runner::local::execution_agent(task, None)
                .map(|agent| format!("{TASK_REPLY_PROFILE_PREFIX}{agent}"))),
        reply_session: Default::default(),
        reply_active_turn_id: None,
    })
}

fn reply_agent_identity(agent: &str, bound: Option<&TaskReplyExecution>) -> SessionAgentIdentity {
    let profile = agent.strip_prefix(TASK_REPLY_PROFILE_PREFIX);
    SessionAgentIdentity {
        agent: profile.unwrap_or(agent).to_owned(),
        label: None,
        acp_agent: bound
            .and_then(|bound| bound.backend.clone())
            .or_else(|| profile.is_none().then(|| agent.to_owned())),
    }
}

fn read_collaboration(value: Option<&Value>) -> Result<StoredCollaboration> {
    Ok(value
        .map(|value| serde_json::from_value(value.clone()))
        .transpose()
        .context("invalid task collaboration data")?
        .unwrap_or_default())
}

pub(crate) fn copy_collaboration(
    source: &Value,
    original_task_id: Option<&TaskId>,
) -> Result<AgentSchedulerTaskCollaborationDto> {
    let original = read_collaboration(source.get(COLLABORATION_KEY))?.detail;
    Ok(AgentSchedulerTaskCollaborationDto {
        start_date: original.start_date,
        due_date: original.due_date,
        issue_links: original_task_id.into_iter().map(|id| AgentSchedulerTaskIssueLink::Task {
            task_id: id.as_str().to_owned(),
            project_id: None,
        }).collect(),
        time_tracking: vw_api_agent_scheduler::AgentSchedulerTaskTimeTracking {
            estimate_minutes: original.time_tracking.estimate_minutes,
            estimate_second_remainder: original.time_tracking.estimate_second_remainder,
            ..Default::default()
        },
        ..Default::default()
    })
}

pub(crate) fn link_task_copy(source: &mut StoredAgentTask, copy: &StoredAgentTask) -> Result<()> {
    let mut metadata = object_metadata(std::mem::take(&mut source.metadata))?;
    let mut collaboration = read_collaboration(metadata.get(COLLABORATION_KEY))?;
    issue_links::add(
        &mut collaboration.detail.issue_links,
        &source.id,
        AgentSchedulerTaskIssueLink::Task { task_id: copy.id.as_str().to_owned(), project_id: None },
        &mut |id| Ok((id == &copy.id).then(|| copy.clone())),
    )?;
    metadata.insert(COLLABORATION_KEY.to_owned(), serde_json::to_value(collaboration)?);
    source.metadata = Value::Object(metadata);
    source.updated_at_ms.0 = source.updated_at_ms.0.max(copy.created_at_ms.0);
    Ok(())
}

pub(crate) fn source_comment(metadata: &Value, id: &str) -> Result<AgentSchedulerTaskCommentDto> {
    read_collaboration(metadata.get(COLLABORATION_KEY))?
        .detail
        .comments
        .into_iter()
        .find(|comment| comment.id == id && !comment.deleted)
        .context("source comment is no longer available on this task")
}

fn read_reactions(value: Option<&Value>) -> Result<ReactionActors> {
    Ok(value
        .map(|value| serde_json::from_value(value.clone()))
        .transpose()
        .context("invalid task reactions")?
        .unwrap_or_default())
}

fn project_reactions(reactions: ReactionActors, viewer: &str) -> Vec<AgentSchedulerTaskReactionDto> {
    reactions
        .into_iter()
        .map(|(emoji, authors)| AgentSchedulerTaskReactionDto {
            emoji,
            count: u32::try_from(authors.len()).unwrap_or(u32::MAX),
            reacted: authors.contains(viewer),
        })
        .collect()
}

fn set_reaction(
    reactions: &mut ReactionActors,
    author: &str,
    emoji: String,
    reacted: bool,
    count: usize,
) -> Result<bool> {
    ensure!(
        TASK_REACTION_GROUPS
            .iter()
            .any(|group| group.emoji.iter().any(|(glyph, _)| *glyph == emoji)),
        "unsupported task reaction"
    );
    if reacted {
        if reactions.get(&emoji).is_some_and(|authors| authors.contains(author)) {
            return Ok(false);
        }
        ensure!(count < MAX_REACTIONS, "task reaction limit reached");
        reactions.entry(emoji).or_default().insert(author.to_owned());
        return Ok(true);
    } else if let Some(authors) = reactions.get_mut(&emoji) {
        let removed = authors.remove(author);
        if authors.is_empty() {
            reactions.remove(&emoji);
        }
        return Ok(removed);
    }
    Ok(false)
}

fn validate_duplicate_of(
    task_id: &TaskId,
    original: &TaskId,
    load_task: &mut dyn FnMut(&TaskId) -> Result<Option<StoredAgentTask>>,
) -> Result<()> {
    let original = load_task(original)?
        .filter(|task| {
            !deleted(task)
                && !task
                    .metadata
                    .get("task_board.archived")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
        })
        .context("original task is unavailable in this project")?;
    let mut visited = HashSet::from([task_id.clone()]);
    let mut current = Some(original);
    while let Some(task) = current {
        ensure!(visited.insert(task.id), "duplicate task relationships cannot create a cycle");
        let Some(next) = task.metadata.get(DUPLICATE_OF_TASK_KEY).and_then(Value::as_str) else {
            break;
        };
        current = load_task(&TaskId::new(next)?)?;
    }
    Ok(())
}

pub(super) fn apply_change(
    metadata: &mut serde_json::Map<String, Value>,
    author: &str,
    change: AgentSchedulerTaskDetailChange,
    agent_turn: Option<PendingTaskReply>,
    now: TimestampMs,
    task_id: &TaskId,
    load_task: &mut dyn FnMut(&TaskId) -> Result<Option<StoredAgentTask>>,
) -> Result<Option<Activity>> {
    let mut stored = read_collaboration(metadata.get(COLLABORATION_KEY))?;
    let detail = &mut stored.detail;
    let mut activity = None;
    match change {
        AgentSchedulerTaskDetailChange::SetReaction { emoji, reacted } => {
            let mut reactions = read_reactions(metadata.get(REACTIONS_KEY))?;
            let count = reactions.values().map(BTreeSet::len).sum();
            let changed = set_reaction(&mut reactions, author, emoji.clone(), reacted, count)?;
            if reactions.is_empty() {
                metadata.remove(REACTIONS_KEY);
            } else {
                metadata.insert(REACTIONS_KEY.to_owned(), serde_json::to_value(reactions)?);
            }
            return Ok(changed.then_some(Activity::ReactionChanged {
                emoji, comment: false, added: reacted,
            }));
        }
        AgentSchedulerTaskDetailChange::SetCommentReaction { id, emoji, reacted } => {
            ensure!(
                detail.comments.iter().any(|comment| comment.id == id && !comment.deleted),
                "comment not found"
            );
            let count = stored
                .comment_reactions
                .values()
                .flat_map(|reactions| reactions.values())
                .map(BTreeSet::len)
                .sum();
            let reactions = stored.comment_reactions.entry(id.clone()).or_default();
            let changed = set_reaction(reactions, author, emoji.clone(), reacted, count)?;
            if reactions.is_empty() {
                stored.comment_reactions.remove(&id);
            }
            activity = changed.then_some(Activity::ReactionChanged {
                emoji, comment: true, added: reacted,
            });
        }
        AgentSchedulerTaskDetailChange::EditComment { id, body, expected_body } => {
            let comment = detail
                .comments
                .iter_mut()
                .find(|comment| comment.id == id && !comment.deleted)
                .context("comment not found")?;
            ensure!(
                comment.agent_comment.is_none() && comment.author == author,
                "only the author can edit this comment"
            );
            let body = body.trim();
            if comment.body == body {
                return Ok(None);
            }
            ensure!(comment.body == expected_body, "comment has changed since editing began");
            validate_comment_body(
                body,
                !comment.attachments.is_empty() || !comment.file_ids.is_empty(),
            )?;
            comment.body = body.to_owned();
            comment.edited_at_ms = Some(now);
            activity = Some(Activity::CommentEdited);
        }
        AgentSchedulerTaskDetailChange::DeleteComment { id } => {
            let Some(comment) = detail.comments.iter_mut().find(|comment| comment.id == id) else {
                return Ok(None);
            };
            ensure!(
                comment.agent_comment.is_none() && comment.author == author,
                "only the author can delete this comment"
            );
            if comment.deleted {
                return Ok(None);
            }
            comment.deleted = true;
            comment.body.clear();
            comment.attachments.clear();
            comment.file_ids.clear();
            comment.agent_turn = None;
            comment.edited_at_ms = None;
            stored.comment_reactions.remove(&id);
            stored.reply_executions.remove(&id);
            activity = Some(Activity::CommentDeleted);
        }
        AgentSchedulerTaskDetailChange::SetThreadResolved { id, resolved } => {
            let root = detail
                .comments
                .iter_mut()
                .find(|comment| comment.id == id && comment.reply_to.is_none())
                .context("comment thread not found")?;
            if root.resolved_at_ms.is_some() == resolved {
                return Ok(None);
            }
            root.resolved_at_ms = resolved.then(|| root.resolved_at_ms.unwrap_or(now));
            activity = Some(if resolved { Activity::ThreadResolved } else { Activity::ThreadReopened });
        }
        AgentSchedulerTaskDetailChange::SetAssignee { assignee } => {
            let assignee = validate_assignee(&assignee)?;
            metadata.insert("assignee".to_owned(), json!(assignee));
            return Ok(None);
        }
        AgentSchedulerTaskDetailChange::SetFollower { member_id, following, keep_viewer_following } => {
            let member_id = validate_assignee(&member_id)?;
            ensure!(!member_id.is_empty(), "task follower must be a member ID");
            let followers = detail.follower_ids.get_or_insert_with(|| {
                if keep_viewer_following && !author.is_empty() {
                    vec![author.to_owned()]
                } else {
                    Vec::new()
                }
            });
            if following {
                if !followers.iter().any(|id| id == member_id) {
                    followers.push(member_id.to_owned());
                }
            } else {
                followers.retain(|id| id != member_id);
            }
        }
        AgentSchedulerTaskDetailChange::SetPriority { priority } => {
            metadata.insert("priority".to_owned(), json!(priority));
            return Ok(None);
        }
        AgentSchedulerTaskDetailChange::SetParent { parent_task_id } => {
            crate::store::tasks::set_parent(task_id, metadata, parent_task_id, load_task)?;
            return Ok(None);
        }
        AgentSchedulerTaskDetailChange::SetSubtaskPhase { phase } => {
            if let Some(phase) = phase {
                ensure!(phase > 0, "subtask phase must be positive");
                metadata.insert(SUBTASK_PHASE_KEY.to_owned(), json!(phase));
            } else {
                metadata.remove(SUBTASK_PHASE_KEY);
            }
            return Ok(None);
        }
        AgentSchedulerTaskDetailChange::SetDuplicateOf { original_task_id } => {
            if let Some(original_id) = original_task_id {
                let original = TaskId::new(original_id)?;
                validate_duplicate_of(task_id, &original, load_task)?;
                metadata.insert(DUPLICATE_OF_TASK_KEY.to_owned(), json!(original.as_str()));
            } else {
                metadata.remove(DUPLICATE_OF_TASK_KEY);
            }
            return Ok(None);
        }
        AgentSchedulerTaskDetailChange::Comment {
            id, reply_to, body, attachments, file_ids, delivery,
        } => {
            ensure!(
                !id.is_empty()
                    && id.len() <= 80
                    && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'),
                "invalid comment ID"
            );
            let body = body.trim();
            let attachments = parse_attachment_links(attachments)?;
            validate_comment_body(body, !attachments.is_empty() || !file_ids.is_empty())?;
            if let Some(existing) = detail.comments.iter().find(|comment| comment.id == id) {
                ensure!(
                    !existing.deleted && existing.agent_comment.is_none() && existing.author == author
                        && existing.body == body
                        && existing.reply_to == reply_to
                        && existing.attachments == attachments
                        && existing.file_ids == file_ids
                        && match (&existing.agent_turn, &delivery) {
                            (None, None) => true,
                            (Some(turn), Some(delivery)) => {
                                (delivery.agent.is_empty() || delivery.agent == turn.agent)
                                    && delivery.execution.as_ref().is_none_or(|options| {
                                        stored.reply_executions.get(&id)
                                            .is_some_and(|execution| execution.matches_selection(options))
                                    })
                            }
                            _ => false,
                        },
                    "comment ID already exists"
                );
                return Ok(None);
            }
            ensure!(delivery.is_some() == agent_turn.is_some(), "invalid task reply delivery");
            if let Some(parent) = &reply_to {
                let parent = detail
                    .comments
                    .iter()
                    .find(|comment| &comment.id == parent && comment.reply_to.is_none())
                    .context("reply must refer to a comment on this task")?;
                ensure!(
                    !parent.deleted || detail.comments.iter().any(|reply| {
                        !reply.deleted && reply.reply_to.as_deref() == Some(parent.id.as_str())
                    }),
                    "comment thread has been deleted"
                );
                ensure!(parent.resolved_at_ms.is_none(), "comment thread has been resolved");
            }
            // A queued or running turn reserves space for its result comment.
            let pending_results = detail.comments.iter()
                .filter(|comment| {
                    comment.agent_turn.as_ref().is_some_and(|turn| {
                        matches!(
                            turn.status,
                            AgentSchedulerTaskAgentTurnStatus::Queued
                                | AgentSchedulerTaskAgentTurnStatus::Running
                        )
                    })
                })
                .count();
            ensure!(
                detail.comments.len() + pending_results + 1 + usize::from(agent_turn.is_some()) <= MAX_COMMENTS,
                "task comment limit reached"
            );
            activity = Some(Activity::CommentPosted { comment_id: id.clone(), reply: reply_to.is_some() });
            let agent_turn = agent_turn.map(|mut pending| {
                pending.turn.agent_binding = Some(reply_agent_identity(
                    &pending.turn.agent,
                    Some(&pending.execution),
                ));
                stored.reply_executions.insert(id.clone(), pending.execution);
                pending.turn
            });
            detail.comments.push(AgentSchedulerTaskCommentDto {
                id,
                reply_to,
                author: author.to_owned(),
                agent_comment: None,
                body: body.to_owned(),
                created_at_ms: now,
                attachments,
                file_ids,
                agent_turn,
                resolved_at_ms: None,
                edited_at_ms: None,
                deleted: false,
                can_manage: false,
                reactions: Vec::new(),
            });
        }
        AgentSchedulerTaskDetailChange::SetStartDate { date } => {
            detail.start_date = validate_date(date)?
        }
        AgentSchedulerTaskDetailChange::SetDueDate { date } => {
            detail.due_date = validate_date(date)?
        }
        AgentSchedulerTaskDetailChange::SetTimeTracking {
            expected_revision,
            started_at_ms,
            ended_at_ms,
            estimate_minutes,
            estimate_second_remainder,
            remaining_minutes_override,
            remaining_second_remainder,
        } => time_tracking::configure(
            &mut detail.time_tracking,
            expected_revision,
            started_at_ms,
            ended_at_ms,
            time_tracking::optional_seconds(estimate_minutes, estimate_second_remainder)?,
            time_tracking::optional_seconds(remaining_minutes_override, remaining_second_remainder)?,
        )?,
        AgentSchedulerTaskDetailChange::SaveWorkLog { log } => {
            let action = if log.expected_revision.is_some() {
                Activity::WorkLogEdited
            } else {
                Activity::WorkLogAdded { work_log_id: log.id.clone() }
            };
            if time_tracking::save_log(&mut detail.time_tracking, author, log, now)? {
                activity = Some(action);
            }
        }
        AgentSchedulerTaskDetailChange::DeleteWorkLog { id, expected_revision } => {
            let deleted =
                time_tracking::delete_log(&mut detail.time_tracking, author, &id, expected_revision)?;
            if !deleted {
                return Ok(None);
            }
            activity = Some(Activity::WorkLogDeleted);
        }
        AgentSchedulerTaskDetailChange::AddIssueLink { link } => {
            issue_links::add(&mut detail.issue_links, task_id, link, load_task)?;
        }
        AgentSchedulerTaskDetailChange::RemoveIssueLink { link } => {
            detail.issue_links.retain(|existing| existing != &link);
        }
        AgentSchedulerTaskDetailChange::LinkPullRequest { url } => {
            let url = parse_pull_request(&url)?;
            if !detail.pull_requests.contains(&url) {
                ensure!(detail.pull_requests.len() < 100, "task pull request limit reached");
                detail.pull_requests.push(url);
            }
        }
        AgentSchedulerTaskDetailChange::UnlinkPullRequest { url } => {
            detail.pull_requests.retain(|link| link != &url);
        }
        AgentSchedulerTaskDetailChange::StopReply { .. } => {
            bail!("stop reply requires the running ACP session")
        }
        AgentSchedulerTaskDetailChange::DeleteAttachment { .. } => {
            bail!("attachment deletion requires the task attachment store")
        }
    }
    validate_date_order(detail)?;
    metadata.insert(COLLABORATION_KEY.to_owned(), serde_json::to_value(stored)?);
    Ok(activity)
}

fn validate_comment_body(body: &str, has_attachments: bool) -> Result<()> {
    ensure!(
        (!body.is_empty() || has_attachments) && body.chars().count() <= 4000,
        "comment must contain text, a link, or a file and at most 4000 characters"
    );
    Ok(())
}

pub fn validate_assignee(assignee: &str) -> Result<&str> {
    let assignee = assignee.trim();
    ensure!(
        assignee.chars().count() <= 120 && !assignee.chars().any(char::is_control),
        "invalid task assignee"
    );
    Ok(assignee)
}

pub(crate) fn initial_collaboration(
    start_date: Option<String>,
    due_date: Option<String>,
) -> Result<AgentSchedulerTaskCollaborationDto> {
    let detail = AgentSchedulerTaskCollaborationDto {
        start_date: validate_date(start_date)?,
        due_date: validate_date(due_date)?,
        ..Default::default()
    };
    validate_date_order(&detail)?;
    Ok(detail)
}

fn validate_date_order(detail: &AgentSchedulerTaskCollaborationDto) -> Result<()> {
    if let (Some(start), Some(due)) = (&detail.start_date, &detail.due_date)
        && start > due
    {
        bail!("task start date must be on or before its due date");
    }
    Ok(())
}

fn parse_attachment_links(attachments: Vec<String>) -> Result<Vec<String>> {
    ensure!(attachments.len() <= 5, "up to five attachment links are allowed");
    let mut links = Vec::with_capacity(attachments.len());
    for attachment in attachments {
        let value = attachment.trim();
        ensure!(
            value.len() <= 2048 && !value.chars().any(char::is_control),
            "invalid attachment link"
        );
        let url = url::Url::parse(value).context("expected an HTTP or HTTPS attachment link")?;
        ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none(),
            "expected an HTTP or HTTPS attachment link without credentials"
        );
        let link = url.to_string();
        if !links.contains(&link) {
            links.push(link);
        }
    }
    Ok(links)
}

pub fn validate_date(date: Option<String>) -> Result<Option<String>> {
    if let Some(date) = &date {
        let parsed = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
            .context("expected a date in YYYY-MM-DD format")?;
        ensure!(
            date.len() == 10 && !date.starts_with("0000") && parsed.to_string() == *date,
            "expected a date in YYYY-MM-DD format"
        );
    }
    Ok(date)
}

fn parse_pull_request(value: &str) -> Result<String> {
    let value = value.trim();
    ensure!(value.len() <= 2048, "pull request URL is too long");
    let mut url = url::Url::parse(value).context("expected an HTTPS pull request URL")?;
    ensure!(
        url.scheme() == "https"
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none(),
        "expected an HTTPS pull request URL without credentials"
    );
    let mut parts = url.path().trim_end_matches('/').rsplit('/');
    let number = parts.next().and_then(|part| part.parse::<u64>().ok());
    let kind = parts.next();
    ensure!(
        number.is_some_and(|number| number > 0)
            && matches!(
                kind,
                Some("pull" | "pulls" | "pull-requests" | "merge_requests" | "pullrequest")
            )
            && parts.filter(|part| !part.is_empty()).count() >= 2,
        "expected a pull request or merge request URL"
    );
    let path = url.path().trim_end_matches('/').to_owned();
    url.set_path(&path);
    url.set_query(None);
    url.set_fragment(None);
    Ok(url.to_string())
}
