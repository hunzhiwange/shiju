//! 任务看板控制区辅助函数的测试，覆盖工位状态、时长和日志摘要。
//! 边界数据验证状态配色、任务租约匹配以及空日志的回退文案。
#[test]
fn test_module_is_wired() {
    let module = std::hint::black_box(module_path!());

    assert!(module.ends_with("helpers_tests"));
}

fn slot(task_id: Option<&str>) -> desktop_task_executor::executor::state::WorktreeSlotSnapshot {
    desktop_task_executor::executor::state::WorktreeSlotSnapshot {
        agent_id: None,
        run_id: None,
        id: "slot-1".to_string(),
        path: "/tmp/slot-1".to_string(),
        branch: "feature/task".to_string(),
        state: desktop_task_executor::executor::state::WorktreeState::Idle,
        leased_task_id: task_id.map(str::to_string),
        taint_reason: None,
    }
}

#[test]
fn worktree_state_text_helpers_cover_all_states() {
    let cases = [
        (
            desktop_task_executor::executor::state::WorktreeState::Idle,
            "空闲",
            "新任务到达后可立即执行；脏现场会在执行前统一整理",
        ),
        (desktop_task_executor::executor::state::WorktreeState::Busy, "忙碌", "当前正在处理任务"),
        (
            desktop_task_executor::executor::state::WorktreeState::Tainted,
            "污染",
            "需要人工或自动修复",
        ),
        (
            desktop_task_executor::executor::state::WorktreeState::Recycling,
            "回收中",
            "正在回收与整理",
        ),
        (desktop_task_executor::executor::state::WorktreeState::Dead, "失效", "当前暂不可用"),
    ];

    for (state, label, hint) in cases {
        assert_eq!(super::worktree_state_label(state), label);
        assert_eq!(super::worktree_state_hint(state), hint);
    }
}

#[test]
fn running_dots_cycles_by_whole_seconds() {
    assert_eq!(super::running_dots(0), "·");
    assert_eq!(super::running_dots(999), "·");
    assert_eq!(super::running_dots(1_000), "··");
    assert_eq!(super::running_dots(2_000), "···");
    assert_eq!(super::running_dots(3_000), "·");
}

#[test]
fn format_duration_ms_uses_seconds_and_zero_fallback() {
    assert_eq!(super::format_duration_ms(0), "0s");
    assert_eq!(super::format_duration_ms(999), "0s");
    assert_eq!(super::format_duration_ms(61_000), "1m 1s");
}

#[test]
fn truncate_log_line_trims_limits_and_handles_empty_input() {
    assert_eq!(super::truncate_log_line("  ok  ", 10), "ok");
    assert_eq!(super::truncate_log_line("abcdef", 3), "abc...");
    assert_eq!(super::truncate_log_line("  ", 10), "...");
    assert_eq!(super::truncate_log_line("界面日志", 2), "界面...");
    assert_eq!(super::truncate_log_line("abc", 0), "...");
}

#[test]
fn slot_task_matches_leased_task_id_only() {
    let (mut app, _task) = crate::control::test_support::TestApp::new();
    let mut task = desktop_task_model::Task::new(1);
    task.id = "task-1".to_string();
    app.task_board_tasks = vec![task];

    assert_eq!(
        super::slot_task(&app.view(), &slot(Some("task-1"))).map(|task| task.id.as_str()),
        Some("task-1")
    );
    assert!(super::slot_task(&app.view(), &slot(Some("missing"))).is_none());
    assert!(super::slot_task(&app.view(), &slot(None)).is_none());
}

#[test]
fn worktree_log_preview_lines_handles_empty_and_missing_task_paths() {
    let (app, _task) = crate::control::test_support::TestApp::new();

    assert_eq!(
        super::worktree_log_preview_lines(&app.view(), &slot(None), 10),
        vec!["等待任务日志..."]
    );
    assert_eq!(
        super::worktree_log_preview_lines(&app.view(), &slot(Some("task-without-record")), 10),
        vec!["任务 task-without-record"]
    );
}

#[test]
fn worktree_log_preview_lines_returns_started_when_task_has_no_visible_logs() {
    let (mut app, _task) = crate::control::test_support::TestApp::new();
    let mut task = desktop_task_model::Task::new(1);
    task.id = "task-1".to_string();
    task.logs = vec![desktop_task_model::TaskLogEntry::new_message(" \n ".to_string())];
    app.task_board_tasks = vec![task];

    assert_eq!(
        super::worktree_log_preview_lines(&app.view(), &slot(Some("task-1")), 10),
        vec!["任务已启动..."]
    );
}

#[test]
fn worktree_log_preview_lines_normalizes_truncates_and_keeps_latest_three() {
    let (mut app, _task) = crate::control::test_support::TestApp::new();
    let mut task = desktop_task_model::Task::new(1);
    task.id = "task-1".to_string();
    task.logs = vec![
        desktop_task_model::TaskLogEntry::new_message("one".to_string()),
        desktop_task_model::TaskLogEntry::new_message("two".to_string()),
        desktop_task_model::TaskLogEntry::new_message("three".to_string()),
        desktop_task_model::TaskLogEntry::new_message("four".to_string()),
        desktop_task_model::TaskLogEntry::new_message("five".to_string()),
        desktop_task_model::TaskLogEntry::new_message("six".to_string()),
        desktop_task_model::TaskLogEntry::new_message("seven".to_string()),
        desktop_task_model::TaskLogEntry::new_message(
            "abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz1\nnext".to_string(),
        ),
    ];
    app.task_board_tasks = vec![task];

    assert_eq!(
        super::worktree_log_preview_lines(&app.view(), &slot(Some("task-1")), 123),
        vec![
            "six".to_string(),
            "seven".to_string(),
            "abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz...".to_string(),
        ]
    );
}

#[test]
fn task_pool_employee_activity_keeps_unavailable_agent_and_task() {
    let mut app = crate::control::test_support::TestApp::new().0;
    app.agent_entries.clear();
    let mut slot = slot(Some("history-task"));
    slot.agent_id = Some("deleted-agent".into());
    slot.run_id = Some("local-run-history".into());
    let activity = super::employee_activity(&app.view(), &slot);
    assert_eq!(activity.key.as_deref(), Some("deleted-agent"));
    assert_eq!(activity.task_id.as_deref(), Some("history-task"));
    assert!(!activity.available);
}
