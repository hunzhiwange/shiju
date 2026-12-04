//! 调度快照、日志与本地运行状态的任务投影。
use desktop_task_model::{StatusRole, Task, TaskLogEntry, TaskLogFieldChanges, TaskLogTitleChange, TaskStatus};

fn task_status_from_agent_scheduler_status(
    status: vw_api_agent_scheduler::AgentTaskStatusDto,
) -> TaskStatus {
    use vw_api_agent_scheduler::AgentTaskStatusDto;

    match status {
        AgentTaskStatusDto::Draft => TaskStatus::Pool,
        AgentTaskStatusDto::Queued
        | AgentTaskStatusDto::Active
        | AgentTaskStatusDto::Assigned
        | AgentTaskStatusDto::Dispatched
        | AgentTaskStatusDto::Acknowledged => TaskStatus::Pending,
        AgentTaskStatusDto::Running => TaskStatus::Running,
        AgentTaskStatusDto::Submitted | AgentTaskStatusDto::Revision => TaskStatus::CodeComplete,
        AgentTaskStatusDto::Blocked | AgentTaskStatusDto::Paused => TaskStatus::Paused,
        AgentTaskStatusDto::Completed => TaskStatus::Completed,
        AgentTaskStatusDto::Failed => TaskStatus::Failed,
        AgentTaskStatusDto::Cancelled | AgentTaskStatusDto::Archived => TaskStatus::Archived,
    }
}

fn task_status_from_agent_scheduler_snapshot(
    snapshot: &vw_api_agent_scheduler::AgentSchedulerTaskBoardTaskDto,
) -> TaskStatus {
    let agent_status = snapshot.status.clone().map(task_status_from_agent_scheduler_status);
    let status_key = vw_api_task::TaskPoolStatus::canonical_status_key(
        snapshot.status_key.trim(),
        snapshot.read_model.workflow_id.as_deref(),
    );
    if !status_key.is_empty()
        && let Some(status) = TaskStatus::parse_key(status_key)
    {
        return status;
    }
    agent_status.unwrap_or(TaskStatus::Pool)
}


fn task_status_from_agent_scheduler_log(
    status_key: Option<&str>,
    status: Option<vw_api_agent_scheduler::AgentTaskStatusDto>,
) -> Option<TaskStatus> {
    status_key
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(TaskStatus::parse_key)
        .or_else(|| status.map(task_status_from_agent_scheduler_status))
}

fn timestamp_ms_to_u64(timestamp_ms: vw_api_transport::TimestampMs) -> u64 {
    u64::try_from(timestamp_ms.0).unwrap_or_default()
}

fn task_log_entry_from_agent_scheduler(
    log: &vw_api_agent_scheduler::AgentSchedulerTaskLogDto,
) -> TaskLogEntry {
    TaskLogEntry {
        localized_message: None,
        timestamp_ms: timestamp_ms_to_u64(log.timestamp_ms),
        status_from: task_status_from_agent_scheduler_log(
            log.from_status_key.as_deref(),
            log.status_from.clone(),
        ),
        status_to: task_status_from_agent_scheduler_log(
            log.to_status_key.as_deref(),
            log.status_to.clone(),
        ),
        message: log.message.clone(),
        title_change: log.title_change.as_ref().map(|change| TaskLogTitleChange {
            seq_no: log.seq_no,
            from: change.from.clone(),
            to: change.to.clone(),
        }),
        field_changes: log.field_changes.clone().map(|details| TaskLogFieldChanges {
            seq_no: log.seq_no,
            details,
        }),
    }
}

fn task_log_entry_matches(left: &TaskLogEntry, right: &TaskLogEntry) -> bool {
    left.timestamp_ms == right.timestamp_ms
        && left.status_from == right.status_from
        && left.status_to == right.status_to
        && left.message == right.message
        && left.title_change == right.title_change
        && left.field_changes == right.field_changes
}

fn merge_agent_scheduler_task_logs(
    task: &mut Task,
    logs: &[vw_api_agent_scheduler::AgentSchedulerTaskLogDto],
) -> bool {
    let mut changed = false;
    for log in logs {
        let entry = task_log_entry_from_agent_scheduler(log);
        if !task.logs.iter().any(|existing| task_log_entry_matches(existing, &entry)) {
            task.logs.push(entry);
            changed = true;
        }
    }
    changed
}


fn runtime_order_no_to_task_order(order_no: i64) -> u32 {
    u32::try_from(order_no.max(0)).unwrap_or(u32::MAX)
}

pub fn apply_agent_scheduler_task_snapshot(
    task: &mut Task,
    snapshot: &vw_api_agent_scheduler::AgentSchedulerTaskBoardTaskDto,
) {
    let next_status = task_status_from_agent_scheduler_snapshot(snapshot);
    let status_changed = task.status != next_status;
    // 任务快照只包含当前状态，历史改动由任务日志同步。
    task.status = next_status;

    if let Some(title) = snapshot.read_model.title.as_ref().filter(|title| !title.trim().is_empty()) {
        task.description.clone_from(title);
    }
    task.priority = snapshot.priority;
    apply_work_item_read_model(task, &snapshot.read_model);
    task.order = runtime_order_no_to_task_order(snapshot.order_no);
    task.model = snapshot.model.clone();
    task.agent = snapshot.agent.clone();
    task.acp_agent = snapshot.acp_agent.clone();
    task.reasoning_effort = snapshot.reasoning_effort;
    task.prompt = snapshot.prompt.clone();
    task.retry_count = snapshot.retry_count;
    task.last_error = snapshot.last_error.clone();
    task.pause_reason = snapshot.pause_reason.clone();
    task.merge_source_branch = snapshot.merge_source_branch.clone();
    task.merge_target_branch = snapshot.merge_target_branch.clone();

    let workspace = snapshot.workspace.as_ref();
    task.selected_worktree_slot_id = snapshot
        .selected_worktree_slot_id
        .clone()
        .or_else(|| workspace.and_then(|workspace| workspace.slot_id.clone()));
    task.selected_worktree_path = snapshot.selected_worktree_path.clone().or_else(|| {
        workspace
            .filter(|workspace| workspace.slot_id.is_some())
            .map(|workspace| workspace.path.clone())
    });
    task.selected_worktree_branch = snapshot
        .selected_worktree_branch
        .clone()
        .or_else(|| workspace.and_then(|workspace| workspace.branch.clone()));

    let updated_at_ms = match timestamp_ms_to_u64(snapshot.updated_at_ms) {
        0 if status_changed => runtime_time::now_ms(),
        timestamp => timestamp,
    };
    if updated_at_ms > 0 {
        task.updated_at_ms = updated_at_ms;
        task.last_active_at_ms = updated_at_ms;
    }

    if let Some(stage) =
        snapshot.run_stage.as_deref().map(str::trim).filter(|stage| !stage.is_empty())
    {
        let message = format!("Agent Scheduler 阶段: {stage}");
        if !task.logs.iter().rev().take(8).any(|entry| entry.message == message) {
            task.add_log(message);
        }
    }
}

fn apply_work_item_read_model(
    task: &mut Task,
    read_model: &vw_api_agent_scheduler::AgentSchedulerTaskBoardTaskReadModelDto,
) {
    task.title_color = read_model.title_color;
    task.task_type = read_model.task_type;
    task.assignee = read_model.assignee.clone().unwrap_or_default();
    task.created_by.clone_from(&read_model.created_by);
    task.follower_ids.clone_from(&read_model.follower_ids);
    task.start_date.clone_from(&read_model.start_date);
    task.due_date.clone_from(&read_model.due_date);
    task.pull_requests.clone_from(&read_model.pull_requests);
    task.scheduled_at.clone_from(&read_model.scheduled_at);
    task.assigned_team.clone_from(&read_model.assigned_team);
    if let Some(created_at_ms) = read_model.created_at_ms {
        task.created_at_ms = timestamp_ms_to_u64(created_at_ms);
    }
    task.resolved = read_model.resolved;
    task.resolution = read_model.resolution;
    task.resolved_at_ms = read_model.resolved_at_ms.and_then(|value| u64::try_from(value.0).ok());
    task.archived = read_model.archived;
    task.label_ids.clone_from(&read_model.label_ids);
    task.module_ids.clone_from(&read_model.module_ids);
    task.affected_version_ids.clone_from(&read_model.affected_version_ids);
    task.release_ids.clone_from(&read_model.release_ids);
    task.properties.clone_from(&read_model.properties);
}

pub fn task_from_agent_scheduler_snapshot(
    snapshot: &vw_api_agent_scheduler::AgentSchedulerTaskBoardTaskDto,
) -> Task {
    let mut task = Task::default();
    task.id = snapshot.task_id.as_ref().to_string();
    task.created_at_ms = timestamp_ms_to_u64(snapshot.updated_at_ms);
    task.updated_at_ms = task.created_at_ms;
    task.last_active_at_ms = task.created_at_ms;
    task.description = snapshot
        .read_model
        .title
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            snapshot
                .prompt
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or(snapshot.task_id.as_ref())
        })
        .to_string();
    task.logs.clear();
    apply_agent_scheduler_task_snapshot(&mut task, snapshot);
    task
}

pub fn mark_task_paused_after_worktree_preallocation_failure(task: &mut Task, error: String) {
    if let Some(started_at) = task.execution_started_at_ms {
        task.last_execution_duration_ms =
            Some(crate::helpers::settings::now_ms().saturating_sub(started_at));
    }
    task.execution_started_at_ms = None;
    task.add_localized_log("[WORKTREE] 执行前预分配失败: %s", vec![(error).to_string().into()]);
    task.mark_paused(format!("Git/worktree 预分配失败: {}", error));
}

pub fn merge_loaded_tasks_preserving_running_state(
    loaded_tasks: Vec<Task>,
    current_tasks: &[Task],
    running_task_ids: &[String],
    pending_persistence_task_ids: &std::collections::HashSet<String>,
) -> Vec<Task> {
    let mut merged = loaded_tasks
        .into_iter()
        .map(|loaded_task| {
            if (running_task_ids.iter().any(|id| id == &loaded_task.id)
                || pending_persistence_task_ids.contains(&loaded_task.id))
                && let Some(current_task) =
                    current_tasks.iter().find(|task| task.id == loaded_task.id)
            {
                return current_task.clone();
            }
            loaded_task
        })
        .collect::<Vec<_>>();

    for current_task in current_tasks {
        if (running_task_ids.iter().any(|id| id == &current_task.id)
            || pending_persistence_task_ids.contains(&current_task.id))
            && !merged.iter().any(|task| task.id == current_task.id)
        {
            merged.push(current_task.clone());
        }
    }

    merged
}

/// 合并权威快照，保留尚未确认持久化的本地结果。
/// 返回更新任务和需刷新日志的 ID；执行器清理保持原有时序。
pub fn apply_agent_scheduler_status(
    tasks: &mut Vec<Task>,
    pending_persistence_task_ids: &std::collections::HashSet<String>,
    executor: &mut desktop_task_executor::executor::state::TaskExecutorState,
    response: vw_api_agent_scheduler::AgentSchedulerTaskBoardStatusResponse,
) -> (Vec<Task>, Vec<String>) {
    let mut updated_tasks = Vec::new();
    let mut updated_task_ids = Vec::new();
    let previous_tasks = std::mem::take(tasks);
    let mut next_tasks = Vec::with_capacity(response.tasks.len() + response.read_model.archived_tasks.len());

    for snapshot in response.tasks.iter().chain(&response.read_model.archived_tasks) {
        let task_id = snapshot.task_id.as_ref().to_string();
        if pending_persistence_task_ids.contains(&task_id)
            && let Some(mut task) = previous_tasks.iter().find(|task| task.id == task_id).cloned()
        {
            apply_work_item_read_model(&mut task, &snapshot.read_model);
            updated_task_ids.push(task_id);
            updated_tasks.push(task.clone());
            next_tasks.push(task);
            continue;
        }
        executor.finish_task(&task_id);
        let mut task = previous_tasks
            .iter()
            .find(|task| task.id == task_id)
            .cloned()
            .unwrap_or_else(|| task_from_agent_scheduler_snapshot(snapshot));
        apply_agent_scheduler_task_snapshot(&mut task, snapshot);
        updated_task_ids.push(task_id);
        updated_tasks.push(task.clone());
        next_tasks.push(task);
    }

    for task in previous_tasks {
        if pending_persistence_task_ids.contains(&task.id)
            && !next_tasks.iter().any(|next_task| next_task.id == task.id)
        {
            updated_task_ids.push(task.id.clone());
            updated_tasks.push(task.clone());
            next_tasks.push(task);
        }
    }

    *tasks = next_tasks;

    (updated_tasks, updated_task_ids)
}

#[cfg(test)]
#[path = "projection_tests.rs"]
mod tests;

pub fn apply_agent_scheduler_logs(
    tasks: &mut [Task],
    responses: Vec<vw_api_agent_scheduler::AgentSchedulerTaskLogsResponse>,
) -> (Vec<Task>, Vec<String>) {
    let mut updated_tasks = Vec::new();
    let mut updated_task_ids = Vec::new();

    for response in responses {
        let task_id = response.task_id.as_ref().to_string();
        if let Some(task) = tasks.iter_mut().find(|task| task.id == task_id)
            && merge_agent_scheduler_task_logs(task, &response.logs)
        {
            updated_task_ids.push(task_id);
            updated_tasks.push(task.clone());
        }
    }

    (updated_tasks, updated_task_ids)
}

pub fn task_board_project_matches(current_project_path: Option<&str>, project_path: &str) -> bool {
    current_project_path == Some(project_path)
}

/// 局部投影上下文，日志编辑器与缓存继续使用既有领域状态。
pub struct BoardProjection<'a> {
    pub logs: crate::helpers::logs::TaskLogsState<'a>,
    pub executor: &'a mut desktop_task_executor::executor::state::TaskExecutorState,
    pub pending: &'a mut std::collections::HashSet<String>,
    pub selected: &'a mut std::collections::HashSet<String>,
    pub loading: &'a mut bool,
    pub settings: &'a mut desktop_task_model::TaskBoardSettings,
}
impl BoardProjection<'_> {
    pub fn status(
        &mut self,
        response: vw_api_agent_scheduler::AgentSchedulerTaskBoardStatusResponse,
    ) -> Vec<Task> {
        self.settings.apply_workflow_snapshot(response.read_model.workflow.clone());
        let (updated, ids) = apply_agent_scheduler_status(
            self.logs.task_board_tasks,
            self.pending,
            self.executor,
            response,
        );
        *self.loading = false;
        if !updated.is_empty() {
            crate::bulk::prune_bulk_selection(self.logs.task_board_tasks, self.selected);
            for id in ids {
                crate::helpers::logs::sync_viewing_logs(&mut self.logs, &id);
            }
        }
        updated
    }
    pub fn log_responses(
        &mut self,
        responses: Vec<vw_api_agent_scheduler::AgentSchedulerTaskLogsResponse>,
    ) -> Vec<Task> {
        let (updated, ids) = apply_agent_scheduler_logs(self.logs.task_board_tasks, responses);
        for id in ids {
            crate::helpers::logs::sync_viewing_logs(&mut self.logs, &id);
        }
        updated
    }
    pub fn loaded(&mut self, tasks: Vec<Task>) {
        *self.logs.task_board_tasks = merge_loaded_tasks_preserving_running_state(
            tasks,
            self.logs.task_board_tasks,
            &self.executor.running_tasks,
            self.pending,
        );
        crate::helpers::logs::sync_task_log_cache_for_loaded_tasks(&mut self.logs);
        *self.loading = false;
        crate::bulk::prune_bulk_selection(self.logs.task_board_tasks, self.selected);
        *self.settings = self.settings.clone().sanitized();
    }
    pub fn acknowledge(&mut self, task_id: &str, _result: &Result<(), String>) {
        self.pending.remove(task_id);
    }
}

pub fn should_schedule_merge(
    settings: &desktop_task_model::TaskBoardSettings,
    tasks: &[Task],
    running: bool,
) -> bool {
    running
        && settings.workflow().is_some_and(|workflow| {
            tasks.iter().any(|task| !task.archived && workflow.status_role(task.status) == Some(StatusRole::Merging))
        })
}
