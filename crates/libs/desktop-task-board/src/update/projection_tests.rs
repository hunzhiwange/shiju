use super::*;

#[test]
fn scheduler_title_changes_keep_distinct_log_sequences_and_localize_the_titles() {
    use vw_api_agent_scheduler::{AgentSchedulerTaskLogDto, AgentSchedulerTaskTitleChangeDto};

    let mut task = Task::new(20);
    task.logs.clear();
    let log = AgentSchedulerTaskLogDto {
        task_id: task.id.clone().into(),
        seq_no: 1,
        timestamp_ms: vw_api_transport::TimestampMs(10),
        from_status_key: None,
        status_from: None,
        to_status_key: None,
        status_to: None,
        message: "Task title changed".into(),
        title_change: Some(AgentSchedulerTaskTitleChangeDto {
            from: "%n 原标题".into(),
            to: "新标题 %s".into(),
        }),
        field_changes: None,
    };
    let logs = [log.clone(), AgentSchedulerTaskLogDto { seq_no: 3, ..log }];
    assert!(merge_agent_scheduler_task_logs(&mut task, &logs));
    assert!(!merge_agent_scheduler_task_logs(&mut task, &logs));
    assert_eq!(task.logs.len(), 2);
    let english = desktop_i18n::I18n::new(config_ui::DesktopLocale::English);
    assert_eq!(
        desktop_task_model::i18n::log_message(english, &task.logs[0]),
        "Title changed: %n 原标题 → 新标题 %s",
    );
}

fn snapshot(
    task_id: &str,
    status_key: &str,
) -> vw_api_agent_scheduler::AgentSchedulerTaskBoardTaskDto {
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskBoardTaskDto, AgentSchedulerTaskBoardTaskReadModelDto,
    };

    AgentSchedulerTaskBoardTaskDto {
        acp_native_selection: None,
        project_id: "project-test".into(),
        task_id: task_id.to_string().into(),
        status_key: status_key.to_string(),
        status: None,
        priority: 1,
        order_no: 0,
        model: "auto".to_string(),
        agent: None,
        acp_agent: None,
        reasoning_effort: None,
        prompt: "test".to_string(),
        retry_count: 0,
        run_id: None,
        run_stage: None,
        workspace: None,
        last_error: None,
        pause_reason: None,
        merge_source_branch: None,
        merge_target_branch: None,
        selected_worktree_path: None,
        selected_worktree_slot_id: None,
        selected_worktree_branch: None,
        read_model: AgentSchedulerTaskBoardTaskReadModelDto::default(),
        updated_at_ms: vw_api_transport::TimestampMs(0),
    }
}

fn response(
    task_id: &str,
    status_key: &str,
) -> vw_api_agent_scheduler::AgentSchedulerTaskBoardStatusResponse {
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskBoardSnapshotReadModelDto, AgentSchedulerTaskBoardStatusResponse,
    };

    AgentSchedulerTaskBoardStatusResponse {
        project_id: "project-test".into(),
        read_model: AgentSchedulerTaskBoardSnapshotReadModelDto::default(),
        tasks: vec![snapshot(task_id, status_key)],
    }
}

#[test]
fn agent_scheduler_snapshot_preserves_task_pending_persistence() {
    let mut pending = std::collections::HashSet::new();
    let mut task = Task::new(1);
    task.id = "T-guarded".to_string();
    task.status = TaskStatus::Completed;
    let mut tasks = vec![task];
    pending.insert("T-guarded".to_string());

    apply_agent_scheduler_status(
        &mut tasks,
        &pending,
        &mut desktop_task_executor::executor::state::TaskExecutorState::default(),
        response("T-guarded", "running"),
    );

    assert_eq!(tasks[0].status, TaskStatus::Completed);
}

#[test]
fn workflow_step_survives_running_success_and_failure_snapshots() {
    use vw_api_agent_scheduler::AgentTaskStatusDto;
    for key in ["pending", "queued", "ops-review"] {
        for runtime in
            [AgentTaskStatusDto::Running, AgentTaskStatusDto::Completed, AgentTaskStatusDto::Failed]
        {
            let mut value = snapshot("task-step", key);
            value.status = Some(runtime);
            value.run_stage = Some("running".into());
            let task = task_from_agent_scheduler_snapshot(&value);
            assert_eq!(task.status, TaskStatus::parse_key(key).unwrap());
            assert!(task.logs.is_empty());
        }
    }
}

#[test]
fn workflow_step_refresh_applies_member_handoff_and_terminal_category() {
    let mut tasks = Vec::new();
    let mut value = response("task-step", "ops-human");
    value.tasks[0].read_model.assignee = Some("login-user".into());
    value.tasks[0].read_model.created_by = Some("creator".into());
    value.tasks[0].read_model.created_at_ms = Some(vw_api_transport::TimestampMs(123));
    value.tasks[0].read_model.resolved = true;
    value.tasks[0].read_model.resolved_at_ms = Some(vw_api_transport::TimestampMs(456));
    value.tasks[0].read_model.start_date = Some("2026-11-28".into());
    value.tasks[0].read_model.due_date = Some("2026-12-01".into());
    value.tasks[0].read_model.pull_requests = vec!["https://example.com/repo/pull/1".into()];
    value.tasks[0].status = Some(vw_api_agent_scheduler::AgentTaskStatusDto::Draft);
    let mut executor = desktop_task_executor::executor::state::TaskExecutorState::default();
    apply_agent_scheduler_status(&mut tasks, &Default::default(), &mut executor, value);
    assert_eq!(tasks[0].status, TaskStatus::Custom("ops-human"));
    assert!(tasks[0].logs.is_empty());
    assert_eq!(tasks[0].assignee, "login-user");
    assert_eq!(tasks[0].created_by.as_deref(), Some("creator"));
    assert_eq!(tasks[0].created_at_ms, 123);
    assert!(tasks[0].resolved);
    assert_eq!(tasks[0].resolution(), desktop_task_model::TaskResolution::Resolved);
    assert_eq!(tasks[0].resolved_at_ms, Some(456));
    assert_eq!(tasks[0].start_date.as_deref(), Some("2026-11-28"));
    assert_eq!(tasks[0].due_date.as_deref(), Some("2026-12-01"));
    assert_eq!(tasks[0].pull_requests, ["https://example.com/repo/pull/1"]);
    let mut value = response("task-step", "ops-done");
    value.tasks[0].read_model.status_category =
        Some(vw_api_task::TaskPoolWorkflowStatusCategoryDto::Done);
    value.tasks[0].status = Some(vw_api_agent_scheduler::AgentTaskStatusDto::Completed);
    value.tasks[0].read_model.resolution = Some(desktop_task_model::TaskResolution::CannotReproduce);
    apply_agent_scheduler_status(&mut tasks, &Default::default(), &mut executor, value);
    assert_eq!(tasks[0].status, TaskStatus::Custom("ops-done"));
    assert_eq!(tasks[0].resolution(), desktop_task_model::TaskResolution::CannotReproduce);
    assert!(tasks[0].logs.is_empty());
    assert!(tasks[0].assignee.is_empty());
    assert!(tasks[0].start_date.is_none());
    assert!(tasks[0].due_date.is_none());
    assert!(tasks[0].pull_requests.is_empty());
    assert!(!tasks[0].resolved);
    assert_eq!(tasks[0].resolved_at_ms, None);
}

#[test]
fn acp_native_21_snapshot_refresh_drops_route_when_stage_takes_over() {
    let mut row = snapshot("task", "pool");
    row.model = desktop_task_model::TASK_MODEL_ACP_NATIVE.into();
    row.acp_agent = Some("custom".into());
    row.acp_native_selection = Some(serde_json::from_value(serde_json::json!({
        "backend":"custom","values":[{"address":"model","value":"a/b"}]
    })).unwrap());
    let mut task = task_from_agent_scheduler_snapshot(&row);
    assert_eq!(task.acp_native_selection, row.acp_native_selection);
    row.model.clear();
    row.acp_agent = None;
    row.agent = Some("stage".into());
    apply_agent_scheduler_task_snapshot(&mut task, &row);
    assert!(task.acp_native_selection.is_none());
    let mut draft = desktop_task_model::TaskDraft::default();
    draft.acp_native_selection = Some(row.acp_native_selection);
    crate::update::forms::apply_task_draft(&mut task, &draft, 1);
    assert!(task.acp_native_selection.is_none());
    let request = crate::helpers::execution::agent_scheduler_new_board_task_request(&task, "", &Default::default());
    assert!(request.acp_native_selection.is_none());
    assert!(request.metadata.get("agent").is_none());
}
