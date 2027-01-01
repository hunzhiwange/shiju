use desktop_task_model::{Task, TaskStatus};
fn task(id: &str, status: TaskStatus) -> Task {
    let mut task = Task::new(1);
    task.id = id.into();
    task.status = status;
    task
}
#[test]
fn task_metadata_patch_copies_editable_fields_without_step_ownership() {
    let mut task = task("T-metadata", TaskStatus::Pending);
    task.prompt = "First line\nSecond line".into();
    task.priority = 42;
    task.order = 7;
    task.model = "provider/model".into();
    task.agent = Some("reviewer".into());
    task.acp_agent = Some("codex".into());
    task.assignee = "Alice".into();
    task.description = "description".into();
    task.auto_promote_delay_ms = Some(5_000);
    let patch = crate::bulk::task_metadata_patch_for_gateway(&task);
    assert_eq!(patch.title.as_deref(), Some("First line"));
    assert_eq!(patch.priority, Some(42));
    assert_eq!(patch.order_no, Some(7));
    assert_eq!(patch.model.as_deref(), Some("provider/model"));
    assert_eq!(patch.prompt.as_deref(), Some(task.prompt.as_str()));
    assert!(patch.status.is_none());
    assert!(patch.status_key.is_none());
    assert!(patch.workflow_id.is_none());
    assert!(patch.status_category.is_none());
    assert!(patch.agent.is_none());
    assert!(patch.acp_agent.is_none());
    assert_eq!(patch.metadata_merge, Some(serde_json::json!({
        "description":"description", "auto_promote_delay_ms":5_000
    })));
    assert!(patch.metadata_remove_keys.is_empty());
}

#[test]
fn clearing_local_acp_does_not_remove_gateway_step_routing() {
    let mut task = task("T-acp", TaskStatus::Pending);
    task.acp_agent = Some("codex".into());
    task.model = desktop_task_model::TASK_MODEL_ACP_NATIVE.into();
    crate::draft::set_task_executor_selection(&mut task, None);
    let patch = crate::bulk::task_metadata_patch_for_gateway(&task);
    assert!(patch.acp_agent.is_none());
    assert!(patch.metadata_remove_keys.is_empty());
    assert_eq!(patch.model.as_deref(), Some(""));
}

#[test]
fn task_metadata_patch_copies_error_pause_and_worktree_fields() {
    let mut task = task("T-worktree", TaskStatus::PrSubmitted);
    task.last_error = Some("merge conflict".into());
    task.pause_reason = Some("manual review".into());
    task.merge_source_branch = Some("feature/a".into());
    task.merge_target_branch = Some("main".into());
    task.selected_worktree_path = Some("/repo/worktree".into());
    task.selected_worktree_slot_id = Some("slot-1".into());
    task.selected_worktree_branch = Some("feature/a".into());
    let patch = crate::bulk::task_metadata_patch_for_gateway(&task);
    assert_eq!(patch.last_error, task.last_error);
    assert_eq!(patch.pause_reason, task.pause_reason);
    assert_eq!(patch.merge_source_branch, task.merge_source_branch);
    assert_eq!(patch.merge_target_branch, task.merge_target_branch);
    assert_eq!(patch.selected_worktree_path, task.selected_worktree_path);
    assert_eq!(patch.selected_worktree_slot_id, task.selected_worktree_slot_id);
    assert_eq!(patch.selected_worktree_branch, task.selected_worktree_branch);
}
mod settings {
    use crate::helpers::settings::*;
    #[test]
    fn interval_accessors_clamp_lower_middle_and_upper_values() {
        let mut settings = desktop_task_model::TaskBoardSettings::default();

        settings.refresh_interval_seconds = 0;
        settings.scheduler_tick_interval_seconds = 0;
        settings.auto_promote_tick_interval_seconds = 0;
        settings.pr_submitted_stall_timeout_seconds = 0;
        assert_eq!(task_board_refresh_interval_secs(&settings), 1);
        assert_eq!(scheduler_tick_interval_secs(&settings), 1);
        assert_eq!(auto_promote_tick_interval_secs(&settings), 1);
        assert_eq!(pr_submitted_stall_timeout_secs(&settings), 300);

        settings.refresh_interval_seconds = 45;
        settings.scheduler_tick_interval_seconds = 15;
        settings.auto_promote_tick_interval_seconds = 90;
        settings.pr_submitted_stall_timeout_seconds = 600;
        assert_eq!(task_board_refresh_interval_secs(&settings), 45);
        assert_eq!(scheduler_tick_interval_secs(&settings), 15);
        assert_eq!(auto_promote_tick_interval_secs(&settings), 90);
        assert_eq!(pr_submitted_stall_timeout_secs(&settings), 600);

        settings.refresh_interval_seconds = u64::MAX;
        settings.scheduler_tick_interval_seconds = u64::MAX;
        settings.auto_promote_tick_interval_seconds = u64::MAX;
        settings.pr_submitted_stall_timeout_seconds = u32::MAX;
        assert_eq!(task_board_refresh_interval_secs(&settings), 3600);
        assert_eq!(scheduler_tick_interval_secs(&settings), 60);
        assert_eq!(auto_promote_tick_interval_secs(&settings), 3600);
        assert_eq!(pr_submitted_stall_timeout_secs(&settings), 3600);
    }
}

mod logs {
    use desktop_task_model::{Task, TaskLogEntry, TaskStatus};
    use iced::widget::text_editor;
    #[derive(Default)]
    struct LogsFixture {
        task_board_logs_editor: iced::widget::text_editor::Content,
        task_board_logs_auto_scroll: bool,
        task_board_logs_scroll_top_line: f32,
        task_board_logs_scroll_remainder: f32,
        task_board_logs_viewport_height: f32,
        current_line_height: f32,
        desktop_locale: config_ui::DesktopLocale,
        task_board_log_cache: std::collections::HashMap<String, Vec<TaskLogEntry>>,
        task_board_tasks: Vec<Task>,
        task_board_viewing_logs: Option<Task>,
        task_board_logs_context_menu_open: bool,
        task_board_logs_context_menu_pos: Option<(f32, f32)>,
    }
    impl LogsFixture {
        fn state(&mut self) -> crate::helpers::logs::TaskLogsState<'_> {
            crate::helpers::logs::TaskLogsState {
                task_board_logs_editor: &mut self.task_board_logs_editor,
                task_board_logs_auto_scroll: &mut self.task_board_logs_auto_scroll,
                task_board_logs_scroll_top_line: &mut self.task_board_logs_scroll_top_line,
                task_board_logs_scroll_remainder: &mut self.task_board_logs_scroll_remainder,
                task_board_logs_viewport_height: &mut self.task_board_logs_viewport_height,
                current_line_height: &mut self.current_line_height,
                desktop_locale: &mut self.desktop_locale,
                task_board_log_cache: &mut self.task_board_log_cache,
                task_board_tasks: &mut self.task_board_tasks,
                task_board_viewing_logs: &mut self.task_board_viewing_logs,
                task_board_logs_context_menu_open: &mut self.task_board_logs_context_menu_open,
                task_board_logs_context_menu_pos: &mut self.task_board_logs_context_menu_pos,
            }
        }
    }
    fn log(timestamp_ms: u64, message: impl Into<String>) -> TaskLogEntry {
        TaskLogEntry {
            localized_message: None,
            timestamp_ms,
            status_from: None,
            status_to: None,
            message: message.into(),
            title_change: None,
            field_changes: None,
        }
    }

    fn task(id: &str, status: TaskStatus, logs: Vec<TaskLogEntry>) -> Task {
        Task { id: id.to_string(), status, logs, ..Task::default() }
    }



    #[test]
    fn apply_and_refresh_task_log_cache_merge_active_logs_and_remove_terminal_cache() {
        let mut app = LogsFixture::default();
        app.task_board_log_cache
            .insert("task-1".to_string(), vec![log(1, "one"), log(2, "cached")]);
        let mut active = task("task-1", TaskStatus::Running, vec![log(1, "one")]);

        crate::helpers::logs::apply_cached_logs_to_task(&mut app.state(), &mut active);
        crate::helpers::logs::refresh_task_log_cache(&mut app.state(), &active);

        assert_eq!(active.logs.len(), 2);
        assert_eq!(active.logs[1].message, "cached");
        assert_eq!(app.task_board_log_cache["task-1"].len(), 2);

        active.status = TaskStatus::Completed;
        crate::helpers::logs::refresh_task_log_cache(&mut app.state(), &active);
        assert!(!app.task_board_log_cache.contains_key("task-1"));
    }

    #[test]
    fn refresh_task_log_cache_by_id_updates_only_existing_task() {
        let mut app = LogsFixture {
            task_board_tasks: vec![task("active", TaskStatus::Running, vec![log(1, "planning")])],
            ..Default::default()
        };
        app.task_board_log_cache.insert("untouched".to_string(), vec![log(2, "keep")]);

        crate::helpers::logs::refresh_task_log_cache_by_id(&mut app.state(), "active");
        crate::helpers::logs::refresh_task_log_cache_by_id(&mut app.state(), "missing");

        assert_eq!(app.task_board_log_cache["active"][0].message, "planning");
        assert_eq!(app.task_board_log_cache["untouched"][0].message, "keep");
    }

    #[test]
    fn sync_task_log_cache_for_loaded_tasks_drops_stale_and_merges_before_status_cleanup() {
        let mut app = LogsFixture::default();
        app.task_board_tasks = vec![
            task("active", TaskStatus::Running, vec![log(1, "one")]),
            task("done", TaskStatus::Completed, vec![log(3, "done")]),
        ];
        app.task_board_log_cache
            .insert("active".to_string(), vec![log(1, "one"), log(2, "cached active")]);
        app.task_board_log_cache
            .insert("done".to_string(), vec![log(3, "done"), log(4, "cached done")]);
        app.task_board_log_cache.insert("stale".to_string(), vec![log(5, "stale")]);

        crate::helpers::logs::sync_task_log_cache_for_loaded_tasks(&mut app.state());

        assert_eq!(app.task_board_tasks[0].logs.len(), 2);
        assert_eq!(app.task_board_tasks[1].logs.len(), 2);
        assert_eq!(app.task_board_log_cache["active"].len(), 2);
        assert!(!app.task_board_log_cache.contains_key("done"));
        assert!(!app.task_board_log_cache.contains_key("stale"));
    }

    #[test]
    fn set_viewing_logs_applies_cache_and_syncs_editor_or_clears_it() {
        let mut app = LogsFixture::default();
        app.task_board_log_cache.insert("viewed".to_string(), vec![log(1_000, "cached")]);
        let viewed = task("viewed", TaskStatus::Running, Vec::new());

        crate::helpers::logs::set_viewing_logs(&mut app.state(), Some(viewed));

        assert_eq!(app.task_board_viewing_logs.as_ref().expect("viewed task").logs.len(), 1);
        assert_eq!(app.task_board_logs_editor.text(), "[00:00:01] cached");

        crate::helpers::logs::set_viewing_logs(&mut app.state(), None);
        assert!(app.task_board_viewing_logs.is_none());
        assert!(app.task_board_logs_editor.text().is_empty());
    }

    #[test]
    fn sync_viewing_logs_updates_viewed_task_and_other_task_cache() {
        let mut app = LogsFixture::default();
        app.task_board_tasks = vec![
            task("viewed", TaskStatus::Running, vec![log(1_000, "updated viewed")]),
            task("other", TaskStatus::Running, vec![log(2_000, "updated other")]),
        ];
        app.task_board_viewing_logs = Some(task("viewed", TaskStatus::Running, Vec::new()));

        crate::helpers::logs::sync_viewing_logs(&mut app.state(), "viewed");
        crate::helpers::logs::sync_viewing_logs(&mut app.state(), "other");

        assert_eq!(
            app.task_board_viewing_logs.as_ref().expect("viewed task").logs[0].message,
            "updated viewed"
        );
        assert!(app.task_board_logs_editor.text().contains("updated viewed"));
        assert_eq!(app.task_board_log_cache["other"][0].message, "updated other");
    }

    #[test]
    fn close_logs_context_menu_resets_open_state_and_position() {
        let mut app = LogsFixture {
            task_board_logs_context_menu_open: true,
            task_board_logs_context_menu_pos: Some((12.0, 34.0)),
            ..Default::default()
        };

        crate::helpers::logs::close_logs_context_menu(&mut app.state());

        assert!(!app.task_board_logs_context_menu_open);
        assert_eq!(app.task_board_logs_context_menu_pos, None);
    }

    #[test]
    fn task_logs_max_scroll_top_line_uses_visible_lines_and_safe_minimums() {
        let mut app = LogsFixture {
            task_board_logs_editor: text_editor::Content::with_text("one\ntwo\nthree\nfour\nfive"),
            task_board_logs_viewport_height: 40.0,
            current_line_height: 20.0,
            ..Default::default()
        };

        assert_eq!(
            crate::helpers::logs::max_scroll_top_line(
                app.task_board_logs_viewport_height,
                app.current_line_height,
                app.task_board_logs_editor.line_count()
            ),
            3.0
        );

        app.task_board_logs_viewport_height = 0.0;
        app.current_line_height = 0.0;
        assert_eq!(
            crate::helpers::logs::max_scroll_top_line(
                app.task_board_logs_viewport_height,
                app.current_line_height,
                app.task_board_logs_editor.line_count()
            ),
            4.0
        );
    }

    #[test]
    fn apply_task_logs_scroll_lines_clamps_bounds_and_tracks_bottom() {
        let mut app = LogsFixture {
            task_board_logs_editor: text_editor::Content::with_text("one\ntwo\nthree\nfour\nfive"),
            task_board_logs_viewport_height: 40.0,
            current_line_height: 20.0,
            task_board_logs_scroll_top_line: 1.0,
            ..Default::default()
        };

        crate::helpers::logs::apply_task_logs_scroll_lines(&mut app.state(), 99);
        assert_eq!(app.task_board_logs_scroll_top_line, 3.0);
        assert!(app.task_board_logs_auto_scroll);

        crate::helpers::logs::apply_task_logs_scroll_lines(&mut app.state(), -99);
        assert_eq!(app.task_board_logs_scroll_top_line, 0.0);
        assert!(!app.task_board_logs_auto_scroll);
    }

    #[test]
    fn restore_and_bottom_scroll_round_and_clamp_target_line() {
        let mut app = LogsFixture {
            task_board_logs_editor: text_editor::Content::with_text("one\ntwo\nthree\nfour\nfive"),
            task_board_logs_viewport_height: 40.0,
            current_line_height: 20.0,
            ..Default::default()
        };

        crate::helpers::logs::restore_task_logs_scroll(&mut app.state(), 1.6);
        assert_eq!(app.task_board_logs_scroll_top_line, 2.0);
        assert!(!app.task_board_logs_auto_scroll);

        crate::helpers::logs::scroll_task_logs_to_bottom(&mut app.state());
        assert_eq!(app.task_board_logs_scroll_top_line, 3.0);
        assert!(app.task_board_logs_auto_scroll);
    }

    #[test]
    fn sync_task_logs_editor_replaces_text_resets_remainder_and_restores_position() {
        let mut app = LogsFixture {
            task_board_logs_editor: text_editor::Content::with_text("old"),
            task_board_logs_auto_scroll: false,
            task_board_logs_scroll_top_line: 1.0,
            task_board_logs_scroll_remainder: 0.75,
            task_board_logs_viewport_height: 20.0,
            current_line_height: 20.0,
            ..Default::default()
        };
        let task = task("sync", TaskStatus::Running, vec![log(1_000, "one\ntwo\nthree")]);

        crate::helpers::logs::sync_task_logs_editor(&mut app.state(), Some(&task));

        assert_eq!(
            app.task_board_logs_editor.text(),
            "[00:00:01] one\n[00:00:01] two\n[00:00:01] three"
        );
        assert_eq!(app.task_board_logs_scroll_remainder, 0.0);
        assert_eq!(app.task_board_logs_scroll_top_line, 1.0);
        assert!(!app.task_board_logs_auto_scroll);
    }
}

#[test]
fn task_metadata_patch_uses_id_for_empty_title() {
    let task = task("T-fallback-title", TaskStatus::Pool);
    let patch = crate::bulk::task_metadata_patch_for_gateway(&task);
    assert_eq!(patch.title.as_deref(), Some("T-fallback-title"));
    assert!(patch.workflow_id.is_none());
}

#[test]
fn acp_native_21_quick_create_copy_import_and_identity_guard() {
    use crate::update::forms::*;
    use desktop_task_model::{TaskDraft, TASK_MODEL_ACP_NATIVE};
    let native = serde_json::json!({"backend":"custom","values":[{"address":"model","value":"a/模型 B"}]});
    let task = task_from_input("work", 20, TaskStatus::Pool,
        InputModelSelection { model: "chat/model", task_mode_enabled: true, executor: Some("custom".into()) },
        Some(InputTaskOptions { priority: "3".into(), model: TASK_MODEL_ACP_NATIVE.into(),
            reasoning_effort: None, agent: Some("profile".into()),
            acp_native_selection: Some(serde_json::from_value(native.clone()).unwrap()) })).unwrap();
    let request = crate::helpers::execution::agent_scheduler_create_task_request(&task, "");
    assert_eq!(request.metadata["model"], TASK_MODEL_ACP_NATIVE);
    assert_eq!(request.metadata["agent"], "profile");
    assert_eq!(serde_json::to_value(request.acp_native_selection).unwrap(), native);
    assert!(request.metadata.get("acp_native_selection").is_none());
    assert!(!crate::helpers::execution::board_accepts_native_selection(
        &desktop_task_model::TaskBoardSettings::new(), task.status, task.agent.as_deref(),
        task.acp_native_selection.as_ref(),
    ));
    let stage_request = crate::helpers::execution::agent_scheduler_new_board_task_request(
        &task, "", &Default::default(),
    );
    assert!(stage_request.acp_native_selection.is_none());
    assert!(stage_request.metadata.get("model").is_none());
    let mut copy = duplicate_task(task.clone(), TaskStatus::Pool);
    let mut draft = TaskDraft::default();
    draft_from_task(&mut draft, &copy);
    draft.priority = "9".into();
    apply_task_draft(&mut copy, &draft, 1);
    assert_eq!(copy.priority, 9);
    assert_eq!(copy.acp_native_selection, task.acp_native_selection);
    assert!(crate::bulk::task_metadata_patch_for_gateway(&copy).acp_native_selection.is_none());
    copy.acp_native_selection.as_mut().unwrap().values.clear();
    assert_eq!(task.acp_native_selection.as_ref().unwrap().values.len(), 1);
    crate::draft::set_task_executor_selection(&mut copy, None);
    assert!(copy.acp_native_selection.is_none());
    assert!(copy.model.is_empty());
    apply_task_draft(&mut copy, &draft, 2);
    assert!(copy.acp_native_selection.is_none());
    let rows = serde_json::json!([{"prompt":"work","model":"acp://native","acp_agent":"custom","acp_native_selection":native}]);
    let imported = crate::import::tasks_from_import_content(
        &rows.to_string(), crate::import::Catalog { settings: Some(&desktop_task_model::TaskBoardSettings::new()), ..Default::default() },
        desktop_i18n::I18n::new(Default::default()),
    ).unwrap();
    assert_eq!(imported[0].acp_native_selection, task.acp_native_selection);
    let mut different = task.clone();
    different.agent = Some("other".into());
    let commands = crate::bulk::native_selection_commands(&[task.clone(), different, copy], &task, None);
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].payload.metadata_update.as_ref().unwrap().acp_native_selection, Some(None));
}

#[test]
fn acp_native_21_stage_requires_matching_profile_and_selection() {
    use crate::helpers::execution::{agent_scheduler_status_key_for_task_status, board_accepts_native_selection};
    let mut settings = desktop_task_model::TaskBoardSettings::new();
    let status = TaskStatus::Pool;
    let key = agent_scheduler_status_key_for_task_status(status, &settings.workflow_id);
    let selection: desktop_task_model::AcpNativeSelection = serde_json::from_value(serde_json::json!({
        "backend":"custom","values":[{"address":"model","value":"team/a"}]
    })).unwrap();
    settings.workflow_snapshot = Some(serde_json::from_value(serde_json::json!({
        "id":settings.workflow_id, "label":"flow", "statuses":[], "initial_status_key":key,
        "steps":[{"status_key":key,"handoff":{"kind":"agent","agent_id":"review","instructions":"review",
            "execution":{"acp_model_source":"cli_local","acp_native_selection":selection}}}]
    })).unwrap());
    assert!(board_accepts_native_selection(&settings, status, Some("review"), Some(&selection)));
    assert!(!board_accepts_native_selection(&settings, status, Some("other"), Some(&selection)));
    let mut changed = selection;
    changed.backend = "other".into();
    assert!(!board_accepts_native_selection(&settings, status, Some("review"), Some(&changed)));
}
