use desktop_task_model::{Task, TaskStatus, TaskBoardSettings, TaskType};
use desktop_task_model::workflow::{DEFAULT_TASK_WORKFLOW_ID, TaskWorkflow, task_workflow_by_id};
use desktop_task_executor::TaskLogStream;
pub const TASK_LOG_UI_MAX_ENTRY_CHARS: usize = 1200;
pub const TASK_LOG_UI_MAX_DETAIL_CHARS: usize = 2000;
pub const TASK_LOG_FLUSH_INTERVAL_MS: u64 = 800;
pub const TASK_EXECUTION_SCAN_BUDGET_MS: u64 = 8;
pub const TASK_RUNNING_LOG_SCAN_BATCH: usize = 6;
#[allow(dead_code)]
pub const TASK_TIMEOUT_SCAN_BATCH: usize = 32;
#[allow(dead_code)]
pub const TASK_BOARD_REFRESH_INTERVAL_SECS: u64 = 60;
#[allow(dead_code)]
pub const TASK_SCHEDULER_TICK_INTERVAL_SECS: u64 = 1;
pub const TASK_AUTO_MERGE_TICK_INTERVAL_SECS: u64 = 10;
pub const AGENT_SCHEDULER_COMMAND_IN_FLIGHT_SYNC_DELAY_SECS: u64 = 2;
#[allow(dead_code)]
pub const TASK_AUTO_PROMOTE_TICK_INTERVAL_SECS: u64 = 30;
pub const TASK_BOARD_WORKTREE_SNAPSHOT_INTERVAL_MS: u64 = 15_000;
#[allow(dead_code)]
pub(super) const TASK_RUNNING_TIMEOUT_GRACE_LOG_MARKER: &str = "超时保活";

pub fn truncate_for_ui(value: &str, max_chars: usize) -> String {
    let total = value.chars().count();
    if total <= max_chars {
        return value.to_string();
    }
    let mut truncated = value.chars().take(max_chars).collect::<String>();
    truncated.push_str(&format!(" ...(已截断，共{}字符)", total));
    truncated
}

pub fn format_task_log_stream_for_ui(
    log: &TaskLogStream,
    max_chars: usize,
) -> Option<String> {
    match log {
        TaskLogStream::Stdout(line) | TaskLogStream::Stderr(line) => {
            if line.trim().is_empty() {
                return None;
            }
            Some(truncate_for_ui(line, max_chars))
        }
        TaskLogStream::ExitStatus { success, code, signal, .. } => Some(if *success {
            format!("执行成功 code={:?}", code)
        } else {
            match signal {
                Some(signal) => format!("执行失败 code={:?} signal={}", code, signal),
                None => format!("执行失败 code={:?}", code),
            }
        }),
    }
}

pub fn append_task_log_stream(task: &mut Task, log: &TaskLogStream) {
    if let Some(line) = format_task_log_stream_for_ui(log, TASK_LOG_UI_MAX_ENTRY_CHARS) {
        task.add_log(line);
    }
}

fn task_workflow_for_agent_scheduler(workflow_id: &str) -> Option<TaskWorkflow> {
    let workflow_id = workflow_id.trim();
    let workflow_id = if workflow_id.is_empty() { DEFAULT_TASK_WORKFLOW_ID } else { workflow_id };
    task_workflow_by_id(workflow_id).or_else(|| task_workflow_by_id(DEFAULT_TASK_WORKFLOW_ID))
}

fn workflow_status_key(workflow: Option<&TaskWorkflow>, status: TaskStatus) -> String {
    workflow
        .and_then(|workflow| workflow.status_definition(status))
        .map(|definition| definition.key().to_string())
        .unwrap_or_else(|| status.to_string_key().to_string())
}

pub fn agent_scheduler_status_key_for_task_status(
    status: TaskStatus,
    workflow_id: &str,
) -> String {
    let workflow = task_workflow_for_agent_scheduler(workflow_id);
    workflow_status_key(workflow.as_ref(), status)
}

fn task_title_for_agent_scheduler(task: &Task) -> String {
    task.description
        .lines()
        .chain(task.prompt.lines())
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or(task.id.as_str())
        .chars()
        .take(120)
        .collect()
}

pub fn agent_scheduler_create_task_request(
    task: &Task,
    workflow_id: &str,
) -> vw_api_agent_scheduler::AgentSchedulerCreateTaskRequest {
    let workflow = task_workflow_for_agent_scheduler(workflow_id);
    let mut request = create_task_request_with_workflow(task, workflow_id, workflow.as_ref());
    request.acp_native_selection = task.acp_native_selection.clone();
    request.metadata["model"] = serde_json::json!(task.model);
    request.metadata["agent"] = serde_json::json!(task.agent);
    request.metadata["acp_agent"] = serde_json::json!(task.acp_agent);
    request.metadata["reasoning_effort"] = serde_json::json!(task.reasoning_effort);
    request
}

/// Finite board creation always enters a workflow in create_task_scoped.
/// An explicit task choice may only agree with the stage, never replace it.
pub fn board_accepts_native_selection(
    settings: &TaskBoardSettings, status: TaskStatus, agent: Option<&str>,
    selection: Option<&desktop_task_model::AcpNativeSelection>,
) -> bool {
    use desktop_task_model::workflow::TaskPoolWorkflowStepHandoffDto;
    let Some(selection) = selection else { return true };
    let key = agent_scheduler_status_key_for_task_status(status, &settings.workflow_id);
    let Some(handoff) = settings.workflow_snapshot.as_ref()
        .filter(|workflow| workflow.id == settings.workflow_id)
        .and_then(|workflow| workflow.handoff(&key))
    else { return false };
    matches!(handoff, TaskPoolWorkflowStepHandoffDto::Agent {
        agent_id, execution: Some(options), ..
    } if Some(agent_id.as_str()) == agent
        && options.acp_model_source == Some(vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal)
        && options.acp_native_selection.as_ref() == Some(selection))
}

pub fn agent_scheduler_new_board_task_request(
    task: &Task,
    workflow_id: &str,
    details: &vw_api_agent_scheduler::AgentSchedulerTaskBoardCreateDetailsDto,
) -> vw_api_agent_scheduler::AgentSchedulerCreateTaskRequest {
    let workflow = task_workflow_for_agent_scheduler(workflow_id);
    let mut request = create_task_request_with_workflow(task, workflow_id, workflow.as_ref());
    request.generate_task_id = true;
    request.metadata[vw_api_agent_scheduler::TASK_BOARD_CREATE_DETAILS_METADATA_KEY] =
        serde_json::json!(details);
    request
}

fn create_task_request_with_workflow(
    task: &Task,
    workflow_id: &str,
    workflow_ref: Option<&TaskWorkflow>,
) -> vw_api_agent_scheduler::AgentSchedulerCreateTaskRequest {
    let task_id = task.id.clone();
    let workflow_metadata_id =
        workflow_ref.map(|workflow| workflow.id().to_string()).unwrap_or_else(|| {
            if workflow_id.trim().is_empty() {
                DEFAULT_TASK_WORKFLOW_ID.to_string()
            } else {
                workflow_id.trim().to_string()
            }
        });
    let status_key = workflow_status_key(workflow_ref, task.status);
    let mut metadata = serde_json::json!({
        "priority": task.priority,
        "assignee": task.assignee,
        "order_no": task.order,
        "prompt": task.prompt,
        "last_error": task.last_error,
        "pause_reason": task.pause_reason,
        "merge_source_branch": task.merge_source_branch,
        "merge_target_branch": task.merge_target_branch,
        "selected_worktree_path": task.selected_worktree_path,
        "selected_worktree_slot_id": task.selected_worktree_slot_id,
        "selected_worktree_branch": task.selected_worktree_branch,
        "task_board.workflow_id": workflow_metadata_id,
        "task_board.status_key": status_key,
    });
    if task.task_type != TaskType::Task || task.title_color.is_some() {
        let details = vw_api_agent_scheduler::AgentSchedulerTaskBoardCreateDetailsDto {
            task_type: (task.task_type != TaskType::Task).then_some(task.task_type),
            title_color: task.title_color,
            ..Default::default()
        };
        metadata[vw_api_agent_scheduler::TASK_BOARD_CREATE_DETAILS_METADATA_KEY] = serde_json::json!(details);
    }
    vw_api_agent_scheduler::AgentSchedulerCreateTaskRequest {
        acp_native_selection: None,
        task_id: task_id.clone(),
        generate_task_id: false,
        title: task_title_for_agent_scheduler(task),
        kind: vw_api_agent_scheduler::AgentTaskKindDto::Finite,
        status: None,
        spec_uri: format!("task-board/{task_id}/spec.md"),
        meta_uri: format!("task-board/{task_id}/meta.json"),
        assigned_to: None,
        team_id: None,
        room_id: None,
        project_room_id: None,
        delegated_to_team: None,
        schedule: None,
        timezone: None,
        next_scheduled_at: None,
        last_executed_at: None,
        metadata,
        created_at_ms: vw_api_transport::TimestampMs(
            i64::try_from(task.created_at_ms).unwrap_or(i64::MAX),
        ),
    }
}

pub fn agent_scheduler_wake_create_task_requests(
    tasks: &[Task],
    workflow_id: &str,
) -> Vec<vw_api_agent_scheduler::AgentSchedulerCreateTaskRequest> {
    let workflow = task_workflow_for_agent_scheduler(workflow_id);
    workflow.map_or_else(Vec::new, |workflow| scheduler_pending_task_requests(tasks, &workflow))
}

pub fn scheduler_pending_task_requests(
    tasks: &[Task],
    workflow: &TaskWorkflow,
) -> Vec<vw_api_agent_scheduler::AgentSchedulerCreateTaskRequest> {
    tasks
        .iter()
        .filter(|task| workflow.status_definition(task.status).is_some_and(|status| status.enabled && !status.is_terminal))
        .map(|task| create_task_request_with_workflow(task, workflow.id(), Some(workflow)))
        .collect()
}

pub fn should_send_agent_scheduler_command_after_create(
    command: vw_api_agent_scheduler::AgentSchedulerCommandKindDto,
    status: &vw_api_agent_scheduler::AgentTaskStatusDto,
) -> bool {
    use vw_api_agent_scheduler::{
        AgentSchedulerCommandKindDto, AgentTaskStatusDto,
    };

    match command {
        AgentSchedulerCommandKindDto::Start | AgentSchedulerCommandKindDto::Promote => !matches!(
            status,
            AgentTaskStatusDto::Assigned
                | AgentTaskStatusDto::Dispatched
                | AgentTaskStatusDto::Acknowledged
                | AgentTaskStatusDto::Running
                | AgentTaskStatusDto::Submitted
        ),
        _ => true,
    }
}

pub fn minutes_to_ms(minutes: u32) -> u64 {
    (minutes.max(1) as u64).saturating_mul(60_000)
}

pub fn retry_backoff_minutes(base_minutes: u32, retry_count: u32) -> u32 {
    let base = base_minutes.clamp(1, 1440) as u64;
    let shift = retry_count.min(31);
    let factor = 1_u64.checked_shl(shift).unwrap_or(u64::MAX);
    base.saturating_mul(factor).min(1440) as u32
}

pub fn failed_retry_max_attempts(settings: &TaskBoardSettings) -> u32 {
    settings.failed_retry_max_attempts.clamp(0, 10)
}

pub(super) fn running_timeout_anchor_ms(task: &Task) -> u64 {
    task.execution_started_at_ms.unwrap_or(task.last_active_at_ms).max(task.last_active_at_ms)
}

pub(super) fn task_has_current_timeout_grace(task: &Task) -> bool {
    let started_at = task.execution_started_at_ms.unwrap_or(0);
    task.logs.iter().rev().any(|entry| {
        entry.timestamp_ms >= started_at
            && entry.message.contains(TASK_RUNNING_TIMEOUT_GRACE_LOG_MARKER)
    })
}

pub fn record_task_worktree_recycle_after_failure(
    task: &mut Task,
    reason: impl Into<String>,
) {
    task.add_localized_log(
        "%s，等待网关运行时清理 worktree 槽位",
        vec![(reason.into()).to_string().into()],
    );
}

#[cfg(test)]
#[path = "execution_tests.rs"]
mod execution_tests;

pub use super::timeouts::apply_execution_timeouts;

pub fn flush_running_task_logs(
    logs: &mut super::logs::TaskLogsState<'_>,
    executor: &mut desktop_task_executor::executor::state::TaskExecutorState,
    cursor: &mut usize,
    tick_started_at: web_time::Instant,
) {
    let running = executor.running_tasks.clone();
    if running.is_empty() {
        (*cursor) = 0;
        return;
    }
    if (*cursor) >= running.len() {
        (*cursor) = 0;
    }
    let max_batch = TASK_RUNNING_LOG_SCAN_BATCH.min(running.len());
    let viewing_task_id = logs.task_board_viewing_logs.as_ref().map(|task| task.id.clone());
    let mut scanned = 0usize;

    while scanned < max_batch {
        if scanned > 0
            && tick_started_at.elapsed()
                >= std::time::Duration::from_millis(TASK_EXECUTION_SCAN_BUDGET_MS)
        {
            break;
        }
        let idx = ((*cursor) + scanned) % running.len();
        let task_id = running[idx].clone();
        let task_logs = executor.poll_task_logs(&task_id);
        if let Some(task) = logs.task_board_tasks.iter_mut().find(|t| t.id == task_id) {
            for log in &task_logs {
                append_task_log_stream(task, log);
            }
        }
        if viewing_task_id.as_deref() == Some(task_id.as_str()) {
            super::logs::sync_viewing_logs(logs, &task_id);
        }
        scanned += 1;
    }
    if scanned > 0 {
        (*cursor) = ((*cursor) + scanned) % running.len();
    }

}

pub fn log_flush_due(last: u64, force: bool, now: u64) -> bool {
    force || now.saturating_sub(last) >= TASK_LOG_FLUSH_INTERVAL_MS
}

pub fn apply_execution_timeouts_and_finish(
    tasks: &mut [Task], settings: &TaskBoardSettings,
    executor: &mut desktop_task_executor::executor::state::TaskExecutorState,
    locks: &[(String, String)], project_path: Option<&str>, cursor: &mut usize,
    tick_started_at: web_time::Instant,
) -> (Vec<Task>, Vec<iced::Task<crate::message::TaskBoardMessage>>) {
    let (changed, finished) = apply_execution_timeouts(tasks, settings, &executor.running_tasks, locks, project_path, cursor, tick_started_at);
    for id in finished { executor.finish_task(&id); }
    (changed, Vec::new())
}

pub fn flush_running_task_logs_throttled(
    logs: &mut super::logs::TaskLogsState<'_>,
    executor: &mut desktop_task_executor::executor::state::TaskExecutorState,
    cursor: &mut usize, last_flush: &mut u64, force: bool,
    tick_started_at: web_time::Instant,
) {
    let now = runtime_time::now_ms();
    if !log_flush_due(*last_flush, force, now) { return; }
    flush_running_task_logs(logs, executor, cursor, tick_started_at);
    *last_flush = now;
}
