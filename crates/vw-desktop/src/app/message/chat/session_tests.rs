#![allow(unused_must_use)]
#[test]
fn session_tests_module_is_wired() {
    assert!(module_path!().ends_with("session_tests"));
}

#[test]
fn chat_reasoning_effort_is_isolated_by_session() {
    use vw_api_chat_identity::ReasoningEffortDto;

    let (mut app, _task) = crate::app::App::new();
    app.session_state.active_session_id = Some("session-a".to_string());
    let _ = super::update(
        &mut app,
        super::ChatMessage::ReasoningEffortSelected(Some(ReasoningEffortDto::High)),
    );

    app.session_state.active_session_id = Some("session-b".to_string());
    let _ = super::update(
        &mut app,
        super::ChatMessage::ReasoningEffortSelected(Some(ReasoningEffortDto::Max)),
    );

    assert_eq!(
        app.get_session_runtime("session-a").reasoning_effort,
        Some(ReasoningEffortDto::High)
    );
    assert_eq!(
        app.get_session_runtime("session-b").reasoning_effort,
        Some(ReasoningEffortDto::Max)
    );

    app.session_state.active_session_id = Some("session-a".to_string());
    app.sync_active_session_preferences();
    assert_eq!(app.current_session_runtime().reasoning_effort, Some(ReasoningEffortDto::High));
    assert_eq!(app.session_state.reasoning_effort, Some(ReasoningEffortDto::High));
    assert_eq!(app.get_session_runtime("session-c").reasoning_effort, None);

    let _ = super::update(&mut app, super::ChatMessage::ReasoningEffortSelected(None));
    assert_eq!(app.session_state.session_reasoning_efforts.get("session-a"), Some(&None));
    app.session_state.session_runtime_states.remove("session-a");
    app.session_state.session_runtime_states.remove("session-b");
    assert_eq!(app.get_session_runtime("session-a").reasoning_effort, None);
    assert_eq!(
        app.get_session_runtime("session-b").reasoning_effort,
        Some(ReasoningEffortDto::Max)
    );
}

fn chat_message(
    role: crate::app::models::ChatRole,
    content: &str,
) -> crate::app::models::ChatMessage {
    crate::app::models::ChatMessage {
        role,
        content: content.to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    }
}

fn session_info(id: &str, title: &str, directory: &str) -> session_info::Info {
    session_info::Info {
        id: id.to_string(),
        slug: format!("{id}-slug"),
        project_id: "project-1".to_string(),
        directory: directory.to_string(),
        parent_id: None,
        summary: None,
        share: None,
        title: title.to_string(),
        version: "0.0.0".to_string(),
        time: session_info::TimeInfo {
            created: 10,
            updated: 20,
            compacting: None,
            archived: None,
        },
        permission: None,
        fork_execution_started: None,
        revert: None,
    }
}

fn queue_item(
    query: &str,
    send_behavior: crate::app::state::ChatSendBehavior,
) -> crate::app::QueueItem {
    crate::app::QueueItem {
        collaboration: None,
        knowledge: None,
        media_model: None,
        created_ms: 10,
        query: query.to_string(),
        attachments: Vec::new(),
        root: None,
        model: None,
        reasoning_effort: None,
        acp_test: false,
        acp_model_source: Default::default(),
        acp_agent: None,
        acp_allowed_tools: None,
        agent: None,
        allowed_tools: None,
        require_agent_tool: false,
        acp_native_selection: None,
        acp_force_new_session: false,
        acp_history_mode: crate::app::state::AcpHistoryReplayMode::Discard,
        acp_recent_count: 3,
        full_access_enabled: false,
        send_behavior,
        request_history_override: None,
        resume_history_only: false,
        workflow_mode_enabled: false,
        goal_mode_enabled: false,
    }
}

fn agent_request(id: u64, session: &str) -> std::sync::Arc<crate::app::AgentRequest> {
    std::sync::Arc::new(crate::app::AgentRequest {
        collaboration: None,
        knowledge: None,
        media_model: None,
        id,
        session: session.to_string(),
        query: "active".to_string(),
        root: None,
        model: None,
        reasoning_effort: None,
        acp_test: false,
        acp_model_source: Default::default(),
        acp_agent: None,
        acp_allowed_tools: None,
        agent: None,
        allowed_tools: None,
        require_agent_tool: false,
        acp_native_selection: None,
        acp_force_new_session: false,
        acp_history_mode: crate::app::state::AcpHistoryReplayMode::Discard,
        acp_recent_count: 3,
        full_access_enabled: Some(false),
        resume_history_only: false,
        workflow_mode_enabled: false,
        goal_mode_enabled: false,
        history: Vec::new(),
    })
}

#[test]
fn compact_action_requests_confirmation_without_sending_chat_or_creating_session() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    let directory = "/workspace/project";
    app.navigation_tabs.project_path = Some(directory.to_string());
    app.session_state.active_session_id = Some(session_id.clone());
    app.session_state.sessions = vec![session_info(&session_id, "Current", directory)];
    app.chat_view.chat = vec![chat_message(crate::app::models::ChatRole::User, "实现快捷消息")];
    app.chat_view.chat_message_ids = vec![None];

    let _task = super::update(
        &mut app,
        super::ChatMessage::CompactSessionRequested {
            session_id: session_id.clone(),
            project_path: directory.to_string(),
        },
    );

    let runtime = app.get_session_runtime(&session_id);
    assert!(runtime.request_lifecycle.active_agent_request.is_none());
    assert_eq!(app.chat_view.chat.len(), 1);
    assert_eq!(app.session_state.sessions.len(), 1);
    assert_eq!(app.session_state.active_session_id.as_deref(), Some(session_id.as_str()));
    assert_eq!(_task.units(), 1);
}

#[test]
fn compact_action_rejects_a_busy_session() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![chat_message(crate::app::models::ChatRole::User, "work")];
    let runtime = app.get_session_runtime_mut(&session_id);
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.active_agent_request = Some(agent_request(7, &session_id));

    let _task = super::update(
        &mut app,
        super::ChatMessage::CompactSessionRequested {
            session_id: session_id.clone(),
            project_path: "/workspace/project".to_string(),
        },
    );

    assert!(app.toast_state.active_toast.as_ref().is_some_and(|toast| toast.message.contains("等待当前回复")));
}


#[test]
fn confirmed_compaction_marks_only_the_target_session_in_progress() {
    let (mut app, _) = crate::app::App::new();
    let directory = "/workspace/project";
    app.session_state.active_session_id = Some("other-session".to_string());
    app.session_state.sessions = vec![
        session_info("target-session", "Target", directory),
        session_info("other-session", "Other", directory),
    ];

    let task = super::update(
        &mut app,
        super::ChatMessage::CompactSessionConfirmationResolved {
            session_id: "target-session".to_string(),
            project_path: directory.to_string(),
            confirmed: true,
        },
    );

    assert_eq!(task.units(), 1);
    assert!(
        app.session_state.sessions
            .iter()
            .find(|session| session.id == "target-session")
            .is_some_and(|session| session.time.compacting.is_some())
    );
    assert!(
        app.session_state.sessions
            .iter()
            .find(|session| session.id == "other-session")
            .is_some_and(|session| session.time.compacting.is_none())
    );
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("other-session"));
}

#[test]
fn compaction_success_preserves_session_and_shows_feedback_without_reloading_history() {
    let (mut app, _) = crate::app::App::new();
    let directory = "/workspace/project";
    app.session_state.active_session_id = Some("session-1".to_string());
    let mut info = session_info("session-1", "Current", directory);
    info.time.compacting = Some(42);
    app.session_state.sessions = vec![info];

    let task = super::update(
        &mut app,
        super::ChatMessage::CompactSessionFinished {
            session_id: "session-1".to_string(),
            project_path: directory.to_string(),
            result: Ok(true),
        },
    );

    assert_eq!(task.units(), 1);
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("session-1"));
    assert!(app.session_state.sessions[0].time.compacting.is_none());
    assert!(app.toast_state.active_toast.as_ref().is_some_and(|toast| toast.message.contains("压缩完成")));
}

#[test]
fn compaction_failure_clears_guard_keeps_session_and_shows_error() {
    let (mut app, _) = crate::app::App::new();
    let directory = "/workspace/project";
    app.session_state.active_session_id = Some("session-1".to_string());
    let mut info = session_info("session-1", "Current", directory);
    info.time.compacting = Some(42);
    app.session_state.sessions = vec![info];

    let task = super::update(
        &mut app,
        super::ChatMessage::CompactSessionFinished {
            session_id: "session-1".to_string(),
            project_path: directory.to_string(),
            result: Err("gateway unavailable".to_string()),
        },
    );

    assert_eq!(task.units(), 1);
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("session-1"));
    assert!(app.session_state.sessions[0].time.compacting.is_none());
    assert!(app.toast_state.active_toast.as_ref().is_some_and(|toast| {
        toast.message.contains("压缩失败") && toast.message.contains("gateway unavailable")
    }));
}

#[test]
fn git_commit_quick_action_asks_ai_for_title_and_summary_before_commit() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    let directory = "/workspace/project";
    app.navigation_tabs.project_path = Some(directory.to_string());
    app.session_state.active_session_id = Some(session_id.clone());
    app.session_state.sessions = vec![session_info(&session_id, "Current", directory)];
    app.git.staged_files_selected = vec!["src/lib.rs".to_string()];

    let _task = super::update(
        &mut app,
        super::ChatMessage::GenerateGitCommitMessage {
            project_path: directory.to_string(),
            action: crate::app::state::QuickMessageGitCommitAction::CommitSelected,
        },
    );

    let runtime = app.get_session_runtime(&session_id);
    let request = runtime.request_lifecycle.active_agent_request.as_ref().expect("AI request should start");
    assert!(request.query.contains("\"title\""));
    assert!(request.query.contains("\"summary\""));
    assert!(request.query.contains("src/lib.rs"));
    assert!(request.query.contains("不要执行暂存或提交"));
    assert!(matches!(
        app.session_state.quick_message_handoff,
        Some(crate::app::state::QuickMessageHandoffState::WaitingForGitCommitMessage {
            request_id,
            ref source_session_id,
            ref project_path,
            action: crate::app::state::QuickMessageGitCommitAction::CommitSelected,
        }) if request_id == request.id
            && source_session_id == &session_id
            && project_path == directory
    ));
    assert!(app.git.git_commit_in_progress);
}

#[test]
fn selected_git_commit_quick_action_requires_a_selection_before_ai_request() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.project_path = Some("/workspace/project".to_string());

    let _task = super::update(
        &mut app,
        super::ChatMessage::GenerateGitCommitMessage {
            project_path: "/workspace/project".to_string(),
            action: crate::app::state::QuickMessageGitCommitAction::CommitSelected,
        },
    );

    assert!(app.session_state.quick_message_handoff.is_none());
    assert!(!app.git.git_commit_in_progress);
    assert!(app.toast_state.active_toast.as_ref().is_some_and(|toast| toast.message.contains("先选择")));
}


#[test]
fn session_agent_selection_changes_defaults_but_keeps_the_full_picker_catalog() {
    let (mut app, _task) = crate::app::App::new();
    app.agents_settings.available_tools = vec![
        "optional_read".to_string(),
        "optional_shell".to_string(),
        "optional_search".to_string(),
    ];
    app.agents_settings.registered_tools = Some(app.agents_settings.available_tools.clone());
    app.agents_settings
        .entries
        .iter_mut()
        .find(|entry| entry.key == "main")
        .unwrap()
        .allowed_tools = app.agents_settings.available_tools.clone();
    let mut worker =
        crate::app::state::DelegateAgentSettingsEntry::from_config("focused-worker", None);
    worker.allowed_tools = vec!["optional_shell".to_string()];
    app.agents_settings.entries.push(worker);

    super::update(
        &mut app,
        super::ChatMessage::SessionAgentSelected(Some("focused-worker".to_string())),
    );

    assert_eq!(
        app.session_tool_inventory(&app.current_session_runtime()).base_tools,
        vec!["optional_shell".to_string()]
    );
    assert_eq!(
        app.session_selectable_tools(&app.current_session_runtime()),
        app.agents_settings.available_tools,
    );

    super::update(
        &mut app,
        super::ChatMessage::SessionAgentSelected(Some(
            crate::app::state::MAIN_AGENT_KEY.to_string(),
        )),
    );

    assert_eq!(
        app.session_tool_inventory(&app.current_session_runtime()).base_tools,
        vec![
            "optional_read".to_string(),
            "optional_search".to_string(),
            "optional_shell".to_string()
        ]
    );
}

#[test]
fn session_mcp_inventory_ignores_global_and_obsolete_results() {
    use gateway_interaction::SessionMcpTool;
    use std::sync::Arc;

    let (mut app, _task) = crate::app::App::new();
    app.agents_settings.registered_tools = Some(vec!["mcp__global__run".into()]);
    let scope = Arc::new(app.session_mcp_tools_query(&app.current_session_runtime()).unwrap());
    let obsolete_request = Arc::new(scope.as_ref().clone());
    app.current_session_runtime_mut().session_mcp_tools = Some((scope.clone(), Arc::default()));
    let tool = SessionMcpTool {
        id: "mcp__selected__run".into(),
        display_name: "selected: Run".into(),
        description: "Run the fixture".into(),
    };

    let _ = super::update(&mut app, super::ChatMessage::SessionMcpToolsLoaded(
        obsolete_request,
        Ok(vec![tool.clone()]),
    ));
    assert!(app.session_mcp_tools(&app.current_session_runtime()).is_empty());

    let _ = super::update(&mut app, super::ChatMessage::SessionMcpToolsLoaded(
        scope,
        Ok(vec![tool]),
    ));
    assert_eq!(
        app.session_tool_inventory(&app.current_session_runtime()).base_tools,
        ["mcp__selected__run"],
    );
    app.agents_settings.entries.iter_mut().find(|entry| entry.key == "main").unwrap()
        .allowed_tools = vec!["mcp__other__run".into()];
    let runtime = app.current_session_runtime();
    assert_eq!(app.session_selectable_tools(&runtime), ["mcp__selected__run"]);
    assert!(app.session_tool_inventory(&runtime).base_tools.is_empty());
    app.current_session_runtime_mut().tool_selector.toggle_manual_tool("mcp__selected__run");
    assert_eq!(
        app.session_allowed_tools_for_request(&app.current_session_runtime()).unwrap(),
        ["mcp__selected__run"],
    );
    app.current_session_runtime_mut().agent = Some("reviewer".into());
    assert!(app.session_mcp_tools(&app.current_session_runtime()).is_empty());
    assert!(app.session_selectable_tools(&app.current_session_runtime()).is_empty());
}

#[test]
fn open_session_tool_selector_tab_selects_and_toggles_popover() {
    use crate::app::state::SessionToolSelectorTab;

    let (mut app, _task) = crate::app::App::new();
    app.popover_visibility.model = true;
    app.popover_visibility.acp = true;
    app.popover_visibility.file = true;
    app.popover_visibility.file_section = Some(desktop_chat_input::popovers::FileMenuSection::Files);

    let _ = super::update(
        &mut app,
        super::ChatMessage::OpenSessionToolSelectorTab(SessionToolSelectorTab::Agent),
    );
    assert!(app.popover_visibility.session_tool_selector);
    assert!(!app.popover_visibility.model);
    assert!(!app.popover_visibility.acp);
    assert!(!app.popover_visibility.file);
    assert!(app.popover_visibility.file_section.is_none());
    assert_eq!(
        app.current_session_runtime().tool_selector.active_tab(),
        SessionToolSelectorTab::Agent
    );

    let _ = super::update(
        &mut app,
        super::ChatMessage::OpenSessionToolSelectorTab(SessionToolSelectorTab::Tools),
    );
    assert!(app.popover_visibility.session_tool_selector);
    assert_eq!(
        app.current_session_runtime().tool_selector.active_tab(),
        SessionToolSelectorTab::Tools
    );
    let selector = &mut app.current_session_runtime_mut().tool_selector;
    selector.set_query("file_read".into());
    selector.select_skill_directory_scope(desktop_settings_skills::types::SkillsDirectoryScope::Project);
    selector.toggle_manual_tool("file_read");

    let _ = super::update(
        &mut app,
        super::ChatMessage::OpenSessionToolSelectorTab(SessionToolSelectorTab::Tools),
    );
    assert!(!app.popover_visibility.session_tool_selector);
    assert_eq!(
        app.current_session_runtime().tool_selector.active_tab(),
        SessionToolSelectorTab::Tools
    );

    let _ = super::update(
        &mut app,
        super::ChatMessage::OpenSessionToolSelectorTab(SessionToolSelectorTab::Skills),
    );
    assert!(app.popover_visibility.session_tool_selector);
    let runtime = app.current_session_runtime();
    assert_eq!(runtime.tool_selector.active_tab(), SessionToolSelectorTab::Skills);
    assert_eq!(runtime.tool_selector.skill_directory_scope(), desktop_settings_skills::types::SkillsDirectoryScope::All);
    assert!(runtime.tool_selector.query().is_empty());
    assert!(runtime.tool_selector.is_manual_tool_selected("file_read"));
}

#[test]
fn queue_edit_restores_only_text_and_removes_the_selected_item() {
    let (mut app, _task) = crate::app::App::new();
    app.session_state.active_session_id = Some("s1".to_string());
    let mut editable = queue_item("edit this text", crate::app::state::ChatSendBehavior::Queue);
    editable.attachments = vec!["/tmp/queued-image.png".to_string()];
    {
        let runtime = app.current_session_runtime_mut();
        runtime.input_editor = iced::widget::text_editor::Content::with_text("replace this draft");
        runtime.request_lifecycle.queue =
            vec![queue_item("keep", crate::app::state::ChatSendBehavior::Queue), editable];
    }

    super::update(&mut app, super::ChatMessage::QueueEdit(1));

    let runtime = app.current_session_runtime();
    assert_eq!(runtime.input_editor.text(), "edit this text");
    assert_eq!(runtime.request_lifecycle.queue.len(), 1);
    assert_eq!(runtime.request_lifecycle.queue[0].query, "keep");
    assert!(app.session_state.files.is_empty(), "queued attachments must not be restored for text editing");

    super::update(&mut app, super::ChatMessage::QueueEdit(9));
    assert_eq!(app.current_session_runtime().input_editor.text(), "edit this text");
}

#[test]
fn recovered_message_ids_ignore_stale_session_and_store_exact_match() {
    let (mut app, _task) = crate::app::App::new();
    app.session_state.active_session_id = Some("active".to_string());
    app.chat_view.chat = vec![
        chat_message(crate::app::models::ChatRole::User, "one"),
        chat_message(crate::app::models::ChatRole::Assistant, "two"),
    ];
    app.chat_view.chat_message_ids = vec![None, None];

    super::update(
        &mut app,
        super::ChatMessage::ResetMessageIdsRecovered {
            session_id: "stale".to_string(),
            msg_idx: 1,
            result: Ok(vec![Some("stale-1".to_string()), Some("stale-2".to_string())]),
        },
    );
    assert_eq!(app.chat_view.chat_message_ids, vec![None, None]);

    let recovered = vec![Some("msg-1".to_string()), Some("msg-2".to_string())];
    super::update(
        &mut app,
        super::ChatMessage::ResetMessageIdsRecovered {
            session_id: "active".to_string(),
            msg_idx: 1,
            result: Ok(recovered.clone()),
        },
    );
    assert_eq!(app.chat_view.chat_message_ids, recovered);
    assert_eq!(app.cached_chat_message_ids("active"), Some(recovered));
}

#[test]
fn reset_session_failure_reports_operation_specific_notification() {
    let (mut app, _task) = crate::app::App::new();
    super::update(
        &mut app,
        super::ChatMessage::ResetSessionFinished {
            result: Err("reset-error".to_string()),
            session_id: "s1".to_string(),
            retained_chat: Vec::new(),
            retained_message_ids: Vec::new(),
            seq_base: 0,
            gateway_user_generation: 0,
        },
    );
    assert_eq!(
        app.notification_state.notifications.last().map(|notification| notification.message.as_str()),
        Some("重置会话失败: reset-error")
    );
}

#[test]
fn fork_desktop_missing_second_user_id_cannot_borrow_an_earlier_id() {
    use crate::app::models::ChatRole::{Tool, User};

    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("source".into());
    app.session_state.sessions = vec![session_info("source", "Source", "/repo")];
    app.chat_view.chat =
        vec![chat_message(User, "same"), chat_message(Tool, "tool"), chat_message(User, "same")];
    app.chat_view.chat_message_ids = vec![Some("first-turn".into()), Some("tool-id".into()), None];

    assert!(crate::app::message::chat::fork_session_anchor_from_user_row(&app, 1).is_none());
    let anchor = crate::app::message::chat::fork_session_anchor_from_user_row(&app, 2);
    assert!(anchor.is_none());
    crate::app::message::chat::update(&mut app, super::ChatMessage::OpenForkSessionDialog(anchor));
    assert!(app.session_state.chat_fork_dialog.is_none());
    assert_eq!(
        app.toast_state.active_toast.as_ref().map(|toast| toast.message.as_str()),
        Some("无法确认此消息的轮次，请重新打开源会话后再试")
    );

    app.chat_view.chat_message_ids[2] = Some("second-turn".into());
    app.session_state.sessions.clear();
    assert!(crate::app::message::chat::fork_session_anchor_from_user_row(&app, 2).is_none());
}

#[test]
fn fork_desktop_ignores_confirmation_after_switching_sessions() {
    use crate::app::models::ChatRole::User;

    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("source".into());
    app.session_state.sessions = vec![session_info("source", "Source", "/repo")];
    app.chat_view.chat = vec![chat_message(User, "same")];
    app.chat_view.chat_message_ids = vec![Some("first-turn".into())];
    let anchor = crate::app::message::chat::fork_session_anchor_from_user_row(&app, 0).unwrap();
    let _ = crate::app::message::chat::update(
        &mut app,
        super::ChatMessage::OpenForkSessionDialog(Some(anchor.clone())),
    );

    app.session_state.active_session_id = Some("other".into());
    let task = super::update(
        &mut app,
        super::ChatMessage::ForkSessionAt {
            anchor: anchor.clone(),
            target: super::ForkSessionTarget::NewWorktree,
        },
    );
    assert!(iced_runtime::task::into_stream(task).is_none());

    app.session_state.active_session_id = Some("source".into());
    app.session_state.session_view_cache.begin_open("source");
    let task = super::update(
        &mut app,
        super::ChatMessage::ForkSessionAt { anchor, target: super::ForkSessionTarget::Local },
    );
    assert!(iced_runtime::task::into_stream(task).is_none());
}

#[test]
fn reset_draft_locally_marks_boundary_and_next_send_uses_trimmed_history() {
    let (mut app, _task) = crate::app::App::new();
    app.session_state.active_session_id = Some("s1".to_string());
    app.navigation_tabs.project_path = Some("/repo".to_string());
    app.current_session_runtime_mut().draft = Some(crate::app::state::SessionDraft {
        collaboration: Default::default(),
        project_path: "/repo".into(),
        directory: "/repo".into(),
        history_len: 3,
    });
    app.chat_view.chat = vec![
        chat_message(crate::app::models::ChatRole::User, "keep"),
        chat_message(crate::app::models::ChatRole::Assistant, "old answer"),
        chat_message(crate::app::models::ChatRole::User, "old follow-up"),
    ];
    app.chat_view.chat_message_ids = vec![None; 3];

    let task = super::update(&mut app, super::ChatMessage::ResetSessionToMessage { msg_idx: 0 });

    assert_eq!(app.chat_view.chat.len(), 1);
    assert_eq!(task.units(), 0);
    assert_eq!(app.session_history_reset_boundary("s1").unwrap(), &[None]);

    app.current_session_runtime_mut().input_editor =
        iced::widget::text_editor::Content::with_text("new question");
    app.model_settings.catalog_directory = crate::app::message::settings::model_catalog_directory(&app);
    app.model_settings.default_model = Some("fixture/default".into());

    let _ = super::send_current_session_input(&mut app);

    let runtime = app.get_session_runtime("s1");
    let request = runtime.request_lifecycle.active_agent_request.as_ref().unwrap();
    assert_eq!(request.history.len(), 1);
    assert_eq!(request.history[0].content, "keep");
    assert_eq!(request.model.as_deref(), Some("fixture/default"));
}

#[test]
fn file_recognition_sends_media_selection_with_the_existing_chat_model() {
    use desktop_session::message::chat::request::{MediaModelChoice, PendingMediaModel};
    use vw_gateway_client::media::{MediaModelSelection, MediaOperation};

    for (operation, file) in [
        (MediaOperation::VideoUnderstand, "/repo/clip.mov"),
        (MediaOperation::AudioTranscribe, "/repo/recording.mp3"),
    ] {
        let (mut app, _) = crate::app::App::new();
        app.session_state.active_session_id = Some("recognition-chat".into());
        app.navigation_tabs.project_path = Some("/repo".into());
        app.session_state.files.push(file.into());
        let runtime = app.current_session_runtime_mut();
        runtime.model = "provider/chat-model".into();
        runtime.input_editor = iced::widget::text_editor::Content::with_text("Analyze this file");
        let selection = MediaModelChoice::Selected(MediaModelSelection {
            operation,
            model_id: "file-recognition-model".into(),
            deployment_id: "provider:media".into(),
        });
        runtime.pending_media_model = Some(PendingMediaModel {
            selection: selection.clone(),
            display_name: "File recognition".into(),
            prompt: "Analyze this file".into(),
        });

        let _ = super::send_current_session_input(&mut app);

        let runtime = app.current_session_runtime();
        let request = runtime.request_lifecycle.active_agent_request.as_ref().unwrap();
        assert_eq!(request.media_model.as_ref(), Some(&selection));
        assert_eq!(request.model.as_deref(), Some("provider/chat-model"));
        assert_eq!(app.chat_model_for_send(&runtime).as_deref(), request.model.as_deref());
    }
}

#[test]
fn preference_messages_update_runtime_and_global_chat_defaults() {
    let (mut app, _task) = crate::app::App::new();
    app.popover_visibility.model = true;
    app.popover_visibility.mode = true;
    app.popover_visibility.acp = true;
    app.current_session_runtime_mut().task_mode_model = "manual-model".to_string();

    super::update(&mut app, super::ChatMessage::ModelSelected("  custom/model  ".to_string()));
    assert_eq!(app.session_state.model, "custom/model");

    assert_eq!(app.current_session_runtime().task_mode_model, "custom/model");
    assert!(!app.popover_visibility.model);
    assert!(!app.popover_visibility.mode);

    super::update(&mut app, super::ChatMessage::ModelInputChanged("   ".to_string()));
    assert!(app.session_state.model.is_empty());

    assert!(app.current_session_runtime().task_mode_model.is_empty());

    app.agents_settings.entries.push(crate::app::state::DelegateAgentSettingsEntry::from_config(
        "fixture-agent",
        Some(config_agent::AgentDefinitionConfig {
            runtime: config_agent_profile::AgentRuntime::Acp { backend: "agent-a".into() },
            ..Default::default()
        }),
    ));
    super::update(
        &mut app,
        super::ChatMessage::SessionAgentSelected(Some("fixture-agent".to_string())),
    );
    assert_eq!(app.session_state.acp_agent.as_deref(), Some("agent-a"));
    assert_eq!(app.current_session_runtime().acp_agent.as_deref(), Some("agent-a"));
    assert!(!app.popover_visibility.acp);

    super::update(&mut app, super::ChatMessage::AcpHistoryRecentCountChanged(" 200 ".to_string()));
    assert_eq!(app.session_state.acp_recent_count, 20);
    assert_eq!(app.current_session_runtime().acp_recent_count, 20);

    super::update(
        &mut app,
        super::ChatMessage::AcpHistoryRecentCountChanged("not-a-number".to_string()),
    );
    assert_eq!(app.session_state.acp_recent_count, 3);
    assert_eq!(app.current_session_runtime().acp_recent_count, 3);
}

#[test]
fn agent_unified_selection_locks_chat_queue_and_active_request() {
    let cases = ["persisted", "chat", "active_request", "queue"];

    for case in cases {
        let (mut app, _task) = crate::app::App::new();
        app.session_state.active_session_id = Some("session-1".to_string());
        app.session_state.acp_agent = Some("original-agent".to_string());
        app.current_session_runtime_mut().acp_agent = Some("original-agent".to_string());
        app.current_session_runtime_mut().agent = Some("original-profile".into());

        if case != "persisted" {
            app.current_session_runtime_mut().draft = Some(crate::app::state::SessionDraft {
                collaboration: Default::default(),
                project_path: "/repo".into(),
                directory: "/repo".into(),
                history_len: 0,
            });
        }
        match case {
            "persisted" => {}
            "chat" => app.chat_view.chat.push(chat_message(crate::app::models::ChatRole::User, "started")),
            "active_request" => {
                app.current_session_runtime_mut().request_lifecycle.active_agent_request =
                    Some(agent_request(7, "session-1"));
            }
            "queue" => app
                .current_session_runtime_mut()
                .request_lifecycle.queue
                .push(queue_item("queued", crate::app::state::ChatSendBehavior::Queue)),
            _ => unreachable!(),
        }

        let _ = super::update(
            &mut app,
            super::ChatMessage::SessionAgentSelected(Some("replacement-agent".to_string())),
        );

        super::update(&mut app, super::ChatMessage::SessionToolSelectorReset);
        assert_eq!(app.current_session_runtime().agent.as_deref(), Some("original-profile"));

        assert_eq!(app.session_state.acp_agent.as_deref(), Some("original-agent"), "case: {case}");
        assert_eq!(
            app.current_session_runtime().acp_agent.as_deref(),
            Some("original-agent"),
            "case: {case}"
        );
        assert!(
            app.toast_state.active_toast
                .as_ref()
                .is_some_and(|toast| toast.message.contains("会话开始后不能切换智能体")),
            "case: {case}"
        );
    }
}

#[test]
fn existing_session_model_selection_preserves_pending_history_restore() {
    let (mut app, _task) = crate::app::App::new();
    app.prepare_historical_session_model("history");
    app.session_state.active_session_id = Some("history".to_string());

    super::update(
        &mut app,
        super::ChatMessage::ModelSelected("provider/user-selection".to_string()),
    );

    assert!(app.restore_session_model_from_history("history", "provider/history-model"));
    assert_eq!(app.get_session_runtime("history").model, "provider/history-model");
}

#[test]
fn historical_session_keeps_its_model_when_switches_are_requested() {
    let (mut app, _task) = crate::app::App::new();
    app.session_state.active_session_id = Some("history".to_string());
    app.chat_view.chat = vec![
        crate::app::models::ChatMessage {
            role: crate::app::models::ChatRole::User,
            content: "question".to_string(),
            model: Some("provider/history-model".to_string()),
            think_timing: Vec::new(),
            processing_timing: None,
        },
        crate::app::models::ChatMessage {
            role: crate::app::models::ChatRole::Assistant,
            content: "answer".to_string(),
            model: Some("provider/history-model".to_string()),
            think_timing: Vec::new(),
            processing_timing: None,
        },
    ];

    let runtime = app.current_session_runtime_mut();
    runtime.model = "provider/history-model".into();
    for message in [
        super::ChatMessage::ModelSelected("provider/new-model".into()),
        super::ChatMessage::ModelInputChanged("provider/new-model".into()),
    ] {
        super::update(&mut app, message);
    }

    assert_eq!(
        app.chat_view.chat.iter().map(|message| message.model.as_deref()).collect::<Vec<_>>(),
        vec![Some("provider/history-model"), Some("provider/history-model")]
    );
    assert_eq!(app.current_session_runtime().model, "provider/history-model");

}

#[test]
fn cancel_pressed_leaves_queue_pending_until_the_gateway_terminal() {
    let (mut app, _task) = crate::app::App::new();

    super::update(&mut app, super::ChatMessage::CancelPressed);
    assert!(app.current_session_runtime().request_lifecycle.active_agent_request.is_none());

    app.session_state.active_session_id = Some("s1".to_string());
    app.session_state.sessions = vec![session_info("s1", "Session", "/repo")];
    super::update(&mut app, super::ChatMessage::CancelPressed);
    assert!(app.get_session_runtime("s1").request_lifecycle.active_agent_request.is_none());

    {
        let runtime = app.get_session_runtime_mut("s1");
        runtime.request_lifecycle.is_requesting = true;
        runtime.request_lifecycle.submit_anim = 2;
        runtime.request_lifecycle.active_agent_request = Some(agent_request(41, "s1"));
        runtime.request_lifecycle.queue.push(queue_item("next request", crate::app::state::ChatSendBehavior::Queue));
    }

    super::update(&mut app, super::ChatMessage::CancelPressed);
    super::stream::update(&mut app, super::ChatMessage::AgentStreamStopFinished(41, Ok(true)));
    let runtime = app.get_session_runtime("s1");
    assert_eq!(runtime.request_lifecycle.active_agent_request.as_ref().unwrap().id, 41);
    assert_eq!(runtime.request_lifecycle.queue.len(), 1);

    super::stream::update(&mut app, super::ChatMessage::AgentStreamCancelled(41, None));

    let runtime = app.get_session_runtime("s1");
    assert!(runtime.request_lifecycle.is_requesting);
    assert_eq!(runtime.request_lifecycle.submit_anim, 0);
    assert!(runtime.request_lifecycle.queue.is_empty());
    let active = runtime.request_lifecycle.active_agent_request.as_ref().expect("queued item should start");
    assert_eq!(active.query, "next request");
    assert_ne!(active.id, 41);
    assert_eq!(
        app.chat_view.chat.last().map(|message| message.role),
        Some(crate::app::models::ChatRole::Assistant)
    );
    assert!(!app.popover_visibility.send_mode);
}

#[test]
fn cancel_pressed_sends_stop_with_the_subscription_still_active() {
    let (mut app, _task) = crate::app::App::new();
    app.session_state.active_session_id = Some("s1".to_string());
    app.session_state.sessions = vec![session_info("s1", "Session", "/repo")];
    {
        let runtime = app.get_session_runtime_mut("s1");
        runtime.request_lifecycle.is_requesting = true;
        runtime.request_lifecycle.active_agent_request = Some(agent_request(41, "s1"));
    }

    let task = super::update(&mut app, super::ChatMessage::CancelPressed);

    assert_eq!(task.units(), 1);
    let runtime = app.get_session_runtime("s1");
    assert!(runtime.request_lifecycle.is_requesting);
    assert_eq!(runtime.request_lifecycle.active_agent_request.as_ref().unwrap().id, 41);
}

#[test]
fn processing_timing_start_uses_runtime_request_start_and_cancel_creates_independent_next_cycle() {
    let (mut app, _task) = crate::app::App::new();
    app.session_state.active_session_id = Some("s1".to_string());
    app.session_state.sessions = vec![session_info("s1", "Session", "/repo")];

    let _ = super::start(
        &mut app,
        queue_item("first request", crate::app::state::ChatSendBehavior::Queue),
        true,
    );
    let first_started = app.chat_view.chat
        .last()
        .and_then(|message| message.processing_timing.as_ref())
        .map(|timing| timing.started_ms)
        .expect("first assistant cycle should start");
    assert_eq!(app.get_session_runtime("s1").request_lifecycle.request_started_ms, first_started);
    let first_id = app.get_session_runtime("s1").request_lifecycle.active_agent_request.unwrap().id;

    app.get_session_runtime_mut("s1")
        .request_lifecycle.queue
        .push(queue_item("next request", crate::app::state::ChatSendBehavior::Queue));
    let _ = super::update(&mut app, super::ChatMessage::CancelPressed);
    super::stream::update(
        &mut app,
        super::ChatMessage::AgentStreamCancelled(first_id, Some(("assistant-1".into(), "user-1".into()))),
    );

    let assistant_timings = app.chat_view.chat
        .iter()
        .filter_map(|message| message.processing_timing.as_ref())
        .collect::<Vec<_>>();
    assert_eq!(assistant_timings.len(), 2);
    assert!(assistant_timings[0].completed_ms.is_some());
    assert!(assistant_timings[1].completed_ms.is_none());
    assert_eq!(app.get_session_runtime("s1").request_lifecycle.request_started_ms, assistant_timings[1].started_ms);
}

#[test]
fn send_starts_turn_focused_on_new_user_message() {
    let (mut first_turn_app, _task) = crate::app::App::new();
    first_turn_app.session_state.active_session_id = Some("first-turn".to_string());
    first_turn_app.session_state.sessions = vec![session_info("first-turn", "Session", "/repo")];
    first_turn_app.chat_view.chat_auto_scroll = true;

    let first_turn_task = super::start(
        &mut first_turn_app,
        queue_item("first question", crate::app::state::ChatSendBehavior::Queue),
        true,
    );

    assert_eq!(first_turn_app.chat_view.chat_virtualizer.turn_focus_user_index(), Some(0));
    assert!(!first_turn_app.chat_view.chat_auto_scroll);
    assert_eq!(first_turn_task.units(), 2);

    let (mut app, _task) = crate::app::App::new();
    app.session_state.active_session_id = Some("s1".to_string());
    app.session_state.sessions = vec![session_info("s1", "Session", "/repo")];
    app.chat_view.chat = vec![
        chat_message(crate::app::models::ChatRole::User, "old question"),
        chat_message(crate::app::models::ChatRole::Assistant, "old answer"),
    ];
    app.chat_view.chat_virtualizer =
        crate::app::components::chat_panel::virtualizer::ChatVirtualizer::from_estimated_heights(
            &[120.0, 180.0],
        );
    app.chat_view.chat_virtualizer.set_viewport_height(320.0);
    app.chat_view.chat_auto_scroll = true;

    let task = super::start(
        &mut app,
        queue_item("new question", crate::app::state::ChatSendBehavior::Queue),
        true,
    );

    assert_eq!(app.chat_view.chat.len(), 4);
    assert_eq!(app.chat_view.chat_virtualizer.turn_focus_user_index(), Some(2));
    assert!(!app.chat_view.chat_auto_scroll);
    assert!(task.units() >= 2);

    let (mut restored_app, _task) = crate::app::App::new();
    restored_app.session_state.active_session_id = Some("restored".to_string());
    restored_app.session_state.sessions = vec![session_info("restored", "Restored", "/repo")];
    let mut restore_item = queue_item("", crate::app::state::ChatSendBehavior::Queue);
    restore_item.resume_history_only = true;

    let _task = super::start(&mut restored_app, restore_item, true);

    assert_eq!(restored_app.chat_view.chat_virtualizer.turn_focus_user_index(), None);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn start_new_workflow_saves_its_parent_draft_before_delayed_tasks() {
    use iced_runtime::{Action, futures::futures::StreamExt};

    let (mut app, _task) = crate::app::App::new();
    app.workspace_state.project_id = Some("project-1".to_string());
    app.navigation_tabs.project_path = Some("/repo".to_string());

    let task = super::stream::with_save_session_hook(
        |session, _| {
            assert_eq!(session.messages.len(), 2);
            assert_eq!(session.messages[0].content, "first question");
            assert_eq!(session.messages[1].role, crate::app::models::ChatRole::Assistant);
            None
        },
        || {
            let mut item = queue_item("first question", crate::app::state::ChatSendBehavior::Queue);
            item.workflow_mode_enabled = true;
            super::start(&mut app, item, false)
        },
    );

    assert!(app.session_state.active_session_id.is_some());
    assert_eq!(app.chat_view.chat.len(), 2);
    assert_eq!(app.chat_view.chat[0].role, crate::app::models::ChatRole::User);
    assert_eq!(app.chat_view.chat[0].content, "first question");
    assert_eq!(app.chat_view.chat[1].role, crate::app::models::ChatRole::Assistant);
    assert!(app.current_session_is_requesting());
    let save = app.current_session_runtime().stream_save;
    assert_eq!(save.dirty_records.len(), 2);
    assert!(save.flush_scheduled);
    let mut actions = iced_runtime::task::into_stream(task).unwrap();
    assert!(matches!(
        actions.next().await,
        Some(Action::Output(crate::app::Message::Chat(__inner)))
     if matches!(__inner.as_ref(), super::ChatMessage::SessionSaveAck)));
}

#[test]
fn start_without_project_reports_error_before_creating_session() {
    let (mut app, _task) = crate::app::App::new();

    super::dispatch_queue_item(
        &mut app,
        queue_item("new conversation", crate::app::state::ChatSendBehavior::Queue),
    );

    assert_eq!(app.input_feedback.error_message.as_deref(), Some("未选择项目，无法创建会话"));
    assert!(app.session_state.active_session_id.is_none());
    assert!(app.session_state.sessions.is_empty());
    assert!(app.chat_view.chat.is_empty());
}

#[test]
fn send_current_session_input_task_mode_clears_files_and_leaves_chat_unstarted() {
    let (mut app, _task) = crate::app::App::new();
    {
        let runtime = app.current_session_runtime_mut();
        runtime.task_mode_enabled = true;
        runtime.task_mode_priority = "7".to_string();
        runtime.input_editor = iced::widget::text_editor::Content::with_text("build feature");
    }
    app.session_state.files = vec!["/tmp/spec.pdf".to_string(), "/tmp/mock.png".to_string()];
    app.model_settings.catalog_directory = crate::app::message::settings::model_catalog_directory(&app);
    app.model_settings.default_model = Some("fixture/default".into());

    let task = super::send_current_session_input(&mut app);

    assert!(iced_runtime::task::into_stream(task.collect()).is_some());
    assert!(app.session_state.files.is_empty());
    assert!(app.chat_view.chat.is_empty());
    assert!(app.chat_view.chat_message_ids.is_empty());
    assert_eq!(app.current_session_runtime().input_editor.text(), "build feature");
}

#[test]
fn send_current_session_input_starts_existing_session_with_selected_context_and_attachments() {
    let (mut app, _task) = crate::app::App::new();
    app.session_state.active_session_id = Some("s1".to_string());
    app.session_state.sessions = vec![session_info("s1", "Session", "/repo")];
    app.session_state.acp_recent_count = 99;
    app.session_state.chat_send_behavior = crate::app::state::ChatSendBehavior::Queue;
    app.agents_settings.entries.clear();
    app.agents_settings.available_tools = vec!["shell".to_string(), "write".to_string()];
    {
        let runtime = app.get_session_runtime_mut("s1");
        runtime.input_editor = iced::widget::text_editor::Content::with_text("inspect");
        runtime.model = "gpt-test".to_string();
        runtime.reasoning_effort = Some(vw_api_chat_identity::ReasoningEffortDto::High);
        runtime.acp_agent = Some("codex".to_string());
        runtime.tool_selector.toggle_manual_tool("shell");
        runtime.tool_selector.toggle_manual_skill("rust");
        runtime.tool_selector.toggle_shiju_skill(crate::app::state::ShijuSkillSelection::new(
            7,
            "code-review".to_string(),
            "Code Review".to_string(),
        ));
    }
    app.session_state.files = vec!["/tmp/diagram.PNG".to_string(), "/tmp/notes.md".to_string()];

    let _ = super::update(&mut app, super::ChatMessage::SendPressed);
    let _ = super::update(
        &mut app,
        super::ChatMessage::AgentInstallationChecked {
            session_id: Some("s1".into()),
            agent: None,
            backend: "codex".into(),
            query: Some("inspect".into()),
            result: Ok(std::collections::BTreeMap::from([("codex".into(), true)])),
        },
    );

    assert!(app.session_state.files.is_empty());
    assert_eq!(app.chat_view.chat.len(), 2);
    assert_eq!(app.chat_view.chat[0].role, crate::app::models::ChatRole::User);
    assert!(app.chat_view.chat[0].content.starts_with("inspect\n\n<session_control_selection>"));
    assert!(app.chat_view.chat[0].content.contains("工具：shell"));
    assert!(app.chat_view.chat[0].content.contains("技能：rust"));
    assert!(app.chat_view.chat[0].content.contains("识矩功能：code-review"));
    assert!(app.chat_view.chat[0].content.contains("[IMAGE:/tmp/diagram.PNG]"));
    assert!(app.chat_view.chat[0].content.contains("[DOCUMENT:/tmp/notes.md]"));
    assert_eq!(app.chat_view.chat[1].role, crate::app::models::ChatRole::Assistant);

    let runtime = app.get_session_runtime("s1");
    let request = runtime.request_lifecycle.active_agent_request.as_ref().expect("request should start");
    assert_eq!(request.model.as_deref(), Some("gpt-test"));
    assert_eq!(
        request.reasoning_effort,
        Some(vw_api_chat_identity::ReasoningEffortDto::High)
    );
    assert_eq!(request.acp_agent.as_deref(), Some("codex"));
    assert_eq!(request.acp_recent_count, 20);
    assert!(request.acp_force_new_session);
    assert_eq!(request.allowed_tools, None);
    assert_eq!(request.agent.as_deref(), Some(crate::app::state::MAIN_AGENT_KEY));
    assert_eq!(runtime.input_editor.text(), "");
    assert_eq!(runtime.last_effective_acp_agent.as_deref(), Some("codex"));
    assert!(!runtime.tool_selector.has_manual_context_selection());
    assert!(runtime.tool_selector.selected_manual_tools().is_empty());
    assert!(runtime.tool_selector.selected_manual_skills().is_empty());
    assert!(runtime.tool_selector.selected_shiju_skills().is_empty());
}

#[test]
fn manual_tools_and_skills_extend_only_the_current_chat_request() {
    let (mut app, _) = crate::app::App::new();
    let session = "manual-context";
    app.session_state.active_session_id = Some(session.into());
    app.session_state.sessions = vec![session_info(session, "Manual context", "/repo")];
    app.agents_settings.registered_tools = Some(vec![
        "file_read".into(), "pdf_read".into(), "memo_create".into(), "sticky_create".into(),
    ]);
    app.agents_settings.entries.iter_mut()
        .find(|entry| entry.key == crate::app::state::MAIN_AGENT_KEY).unwrap()
        .allowed_tools = vec!["file_read".into()];
    app.model_settings.catalog_directory = crate::app::message::settings::model_catalog_directory(&app);
    app.model_settings.default_model = Some("fixture/default".into());
    app.get_session_runtime_mut(session).input_editor =
        iced::widget::text_editor::Content::with_text("保存结论");
    let defaults = app.session_allowed_tools_for_request(&app.current_session_runtime());
    for id in ["file_read", "pdf_read", "memo_create"] {
        let _ = super::update(&mut app, super::ChatMessage::SessionManualToolSelected(id.into()));
    }
    let _ = super::update(&mut app, super::ChatMessage::SessionSkillSelected("summarize".into()));
    let _ = super::send_current_session_input(&mut app);

    let runtime = app.get_session_runtime(session);
    let request = runtime.request_lifecycle.active_agent_request.as_ref().expect("request should start");
    let tools = request.allowed_tools.as_ref().unwrap();
    for id in ["file_read", "pdf_read", "memo_create"] {
        assert_eq!(tools.iter().filter(|tool| tool.as_str() == id).count(), 1);
    }
    assert!(!tools.iter().any(|tool| tool == "sticky_create"));
    assert!(app.chat_view.chat[0].content.contains("技能：summarize"));
    assert!(!runtime.tool_selector.has_manual_context_selection());
    assert_eq!(app.session_allowed_tools_for_request(&runtime), defaults);
}

#[test]
fn request_preserves_registered_agent_tool_without_desktop_prompt() {
    let (mut app, _task) = crate::app::App::new();
    app.session_state.active_session_id = Some("root-subagent".to_string());
    app.session_state.sessions = vec![session_info("root-subagent", "Root Subagent", "/repo")];
    app.session_state.chat_send_behavior = crate::app::state::ChatSendBehavior::Queue;
    app.agents_settings.available_tools = vec!["shell".to_string(), "AgentTool".to_string()];
    app.agents_settings.registered_tools = Some(app.agents_settings.available_tools.clone());
    app.agents_settings
        .entries
        .iter_mut()
        .find(|entry| entry.key == crate::app::state::MAIN_AGENT_KEY)
        .expect("main agent should exist")
        .allowed_tools = vec!["shell".to_string()];
    {
        let runtime = app.get_session_runtime_mut("root-subagent");
        runtime.input_editor = iced::widget::text_editor::Content::with_text("delegate this work");
    }
    app.model_settings.catalog_directory = crate::app::message::settings::model_catalog_directory(&app);
    app.model_settings.default_model = Some("fixture/default".into());

    let _ = super::send_current_session_input(&mut app);

    let runtime = app.get_session_runtime("root-subagent");
    let request = runtime.request_lifecycle.active_agent_request.as_ref().expect("request should start");
    assert!(!request.require_agent_tool);
    assert!(
        request.history.iter().all(|message| !message.content.contains("AgentTool-First Mode"))
    );
    assert_eq!(
        request.allowed_tools.as_ref().expect("restricted tools"),
        &["AgentTool".to_string(), "shell".to_string()]
    );
}

#[test]
fn request_does_not_add_unregistered_agent_tool() {
    let (mut app, _task) = crate::app::App::new();
    app.session_state.active_session_id = Some("root-standard".to_string());
    app.session_state.sessions = vec![session_info("root-standard", "Root Standard", "/repo")];
    app.session_state.chat_send_behavior = crate::app::state::ChatSendBehavior::Queue;
    app.agents_settings.available_tools = vec!["shell".to_string(), "AgentTool".to_string()];
    app.agents_settings.registered_tools = Some(vec!["shell".to_string()]);
    app.agents_settings
        .entries
        .iter_mut()
        .find(|entry| entry.key == crate::app::state::MAIN_AGENT_KEY)
        .expect("main agent should exist")
        .allowed_tools = vec!["shell".to_string()];
    {
        let runtime = app.get_session_runtime_mut("root-standard");
        runtime.input_editor = iced::widget::text_editor::Content::with_text("handle this work");
    }
    app.model_settings.catalog_directory = crate::app::message::settings::model_catalog_directory(&app);
    app.model_settings.default_model = Some("fixture/default".into());

    let _ = super::send_current_session_input(&mut app);

    let runtime = app.get_session_runtime("root-standard");
    let request = runtime.request_lifecycle.active_agent_request.as_ref().expect("request should start");
    assert!(!request.require_agent_tool);
    assert_eq!(request.allowed_tools.as_ref().expect("restricted tools"), &["shell".to_string()]);
    assert!(
        request.history.iter().all(|message| !message.content.contains("AgentTool-First Mode"))
    );
}

#[test]
fn recovered_reset_mismatch_keeps_local_history() {
    let (mut app, _task) = crate::app::App::new();
    app.session_state.active_session_id = Some("s1".to_string());
    app.session_state.sessions = vec![session_info("s1", "Session", "/repo")];
    app.chat_view.chat = vec![
        chat_message(crate::app::models::ChatRole::User, "keep"),
        chat_message(crate::app::models::ChatRole::Assistant, "drop"),
    ];
    app.chat_view.chat_message_ids = vec![None, None];

    super::update(
        &mut app,
        super::ChatMessage::ResetMessageIdsRecovered {
            session_id: "s1".to_string(),
            msg_idx: 0,
            result: Ok(Vec::new()),
        },
    );

    assert_eq!(app.chat_view.chat.len(), 2);
    assert_eq!(app.chat_view.chat[0].content, "keep");
    assert!(app.session_history_reset_boundary("s1").is_none());
}

#[test]
fn published_reset_sends_one_gateway_task_and_waits_before_changing_history() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("s1".into());
    app.session_state.sessions = vec![session_info("s1", "Session", "/repo")];
    let messages = vec![
        chat_message(crate::app::models::ChatRole::User, "keep"),
        chat_message(crate::app::models::ChatRole::Assistant, "discard on confirmation"),
    ];
    app.chat_view.chat.clone_from(&messages);
    app.chat_view.chat_message_ids = vec![Some("m1".into()), Some("m2".into())];

    let task = super::update(&mut app, super::ChatMessage::ResetSessionToMessage { msg_idx: 0 });

    assert_eq!(task.units(), 1);
    assert_eq!(app.chat_view.chat, messages);
    assert!(app.current_session_runtime().history_reset_pending);
}

#[test]
fn reset_session_finished_success_updates_session_indexes_and_cached_chat() {
    let (mut app, _task) = crate::app::App::new();
    let original = session_info("s1", "Before", "/repo");
    let mut updated = session_info("s1", "After", "/repo");
    updated.time.updated = 99;
    app.session_state.active_session_id = Some("other".to_string());
    app.session_state.sessions = vec![original.clone()];
    app.workspace_state.project_sessions.insert("/repo".to_string(), vec![original]);
    let retained_chat = vec![chat_message(crate::app::models::ChatRole::User, "kept")];
    let retained_message_ids = vec![Some("m1".to_string())];

    let task = super::update(
        &mut app,
        super::ChatMessage::ResetSessionFinished {
            result: Ok(updated.clone()),
            session_id: "s1".to_string(),
            retained_chat: retained_chat.clone(),
            retained_message_ids: retained_message_ids.clone(),
            seq_base: 100,
            gateway_user_generation: 0,
        },
    );

    assert_eq!(task.units(), 0);
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("other"));
    assert_eq!(app.session_state.sessions[0].title, "After");
    assert_eq!(app.workspace_state.project_sessions.get("/repo").unwrap()[0].title, "After");
    assert_eq!(app.cached_chat_messages("s1").unwrap().as_ref(), retained_chat.as_slice());
    assert_eq!(app.cached_chat_message_ids("s1"), Some(retained_message_ids));
    assert_eq!(app.get_session_runtime("s1").stream_save.seq_base, 100);
    assert!(app.session_state.chat_reset_menu_idx.is_none());
}

#[test]
fn start_leaves_persisting_chat_turns_to_the_gateway() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("s1".into());
    app.session_state.sessions = vec![session_info("s1", "Session", "/repo")];
    app.chat_view.chat = vec![
        chat_message(crate::app::models::ChatRole::User, "old question"),
        chat_message(crate::app::models::ChatRole::Assistant, "old answer"),
    ];
    app.chat_view.chat_message_ids = vec![Some("msg-user".into()), Some("msg-assistant".into())];
    let task = super::start(
        &mut app,
        queue_item("new question", crate::app::state::ChatSendBehavior::Queue),
        true,
    );
    assert_eq!(task.units(), 4);
    let save = app.get_session_runtime("s1").stream_save;
    assert!(save.dirty_records.is_empty());
    assert!(save.in_flight.is_none());
    assert_eq!(app.chat_view.chat[2].content, "new question");
}

#[test]
fn start_preserves_absolute_sequences_for_paged_history() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("paged".into());
    app.session_state.sessions = vec![session_info("paged", "Session", "/repo")];
    app.chat_view.chat = vec![
        chat_message(crate::app::models::ChatRole::User, "old question"),
        chat_message(crate::app::models::ChatRole::Assistant, "old answer"),
    ];
    app.get_session_runtime_mut("paged").stream_save.seq_base = 100;
    let mut item = queue_item("new question", crate::app::state::ChatSendBehavior::Queue);
    item.workflow_mode_enabled = true;
    let _task = super::start(&mut app, item, true);
    let records = &app.get_session_runtime("paged").stream_save.dirty_records;
    assert_eq!(records.iter().map(|record| record.seq_no).collect::<Vec<_>>(), vec![102, 103]);
}

#[test]
fn new_session_project_resolution_continues_first_send() {
    let (mut app, _task) = crate::app::App::new();
    app.navigation_tabs.project_path = Some("/repo".to_string());
    let item = queue_item("first question", crate::app::state::ChatSendBehavior::Queue);
    let task = super::start(&mut app, item.clone(), false);
    assert_eq!(task.units(), 1);
    assert!(app.input_feedback.error_message.is_none());
    assert!(app.session_state.sessions.is_empty());
    let stream_id = app.session_state.agent_stream_id;
    let _task = super::update(
        &mut app,
        super::ChatMessage::NewSessionProjectResolved {
            project_path: "/repo".to_string(),
            stream_id,
            pending: Box::new(super::PendingSessionSend { item, keep: false }),
            result: Ok("resolved-project".to_string()),
        },
    );
    assert_eq!(app.workspace_state.project_id.as_deref(), Some("resolved-project"));
    assert!(app.session_state.sessions.is_empty());
    assert_eq!(app.chat_view.chat[0].content, "first question");
    assert!(app.current_session_is_requesting());
}

#[test]
fn new_session_project_resolution_ignores_stale_responses() {
    for (path, stream_id, active_session) in
        [("/other", 7, None), ("/repo", 6, None), ("/repo", 7, Some("existing"))]
    {
        let (mut app, _task) = crate::app::App::new();
        app.navigation_tabs.project_path = Some(path.to_string());
        app.session_state.agent_stream_id = 7;
        app.session_state.active_session_id = active_session.map(str::to_string);
        let _task = super::update(
            &mut app,
            super::ChatMessage::NewSessionProjectResolved {
                project_path: "/repo".to_string(),
                stream_id,
                pending: Box::new(super::PendingSessionSend {
                    item: queue_item("question", crate::app::state::ChatSendBehavior::Queue),
                    keep: false,
                }),
                result: Ok("old-project".to_string()),
            },
        );
        assert!(app.workspace_state.project_id.is_none());
        assert!(app.session_state.sessions.is_empty());
        assert!(app.chat_view.chat.is_empty());
    }
}

#[test]
fn new_session_project_resolution_failure_preserves_attachments() {
    let (mut app, _task) = crate::app::App::new();
    app.navigation_tabs.project_path = Some("/repo".to_string());
    let mut item = queue_item("question", crate::app::state::ChatSendBehavior::Queue);
    item.attachments.push("/repo/file.txt".to_string());
    let stream_id = app.session_state.agent_stream_id;
    let _task = super::update(
        &mut app,
        super::ChatMessage::NewSessionProjectResolved {
            project_path: "/repo".to_string(),
            stream_id,
            pending: Box::new(super::PendingSessionSend { item, keep: false }),
            result: Err("gateway unavailable".to_string()),
        },
    );
    assert_eq!(app.session_state.files, vec!["/repo/file.txt"]);
    assert!(app.session_state.sessions.is_empty());
}

#[test]
fn agent_unified_selection_dispatches_selected_runtime() {
    let (mut app, _) = crate::app::App::new();
    app.agents_settings.entries.push(crate::app::state::DelegateAgentSettingsEntry::from_config(
        "acp-codex",
        Some(config_agent::AgentDefinitionConfig {
            runtime: config_agent_profile::AgentRuntime::Acp { backend: "codex".into() },
            ..Default::default()
        }),
    ));
    let _ =
        super::update(&mut app, super::ChatMessage::SessionAgentSelected(Some("acp-codex".into())));
    assert_eq!(app.current_session_runtime().agent.as_deref(), Some("acp-codex"));
    assert_eq!(app.current_session_runtime().acp_agent.as_deref(), Some("codex"));
    let _ = super::update(&mut app, super::ChatMessage::SessionAgentSelected(None));
    assert_eq!(app.current_session_runtime().acp_agent, None);
}

#[test]
fn agent_unified_selection_rejects_disabled_and_started_sessions() {
    let (mut app, _) = crate::app::App::new();
    let mut entry = crate::app::state::DelegateAgentSettingsEntry::from_config("acp-codex", None);
    entry.enabled = false;
    app.agents_settings.entries.push(entry);
    let _ =
        super::update(&mut app, super::ChatMessage::SessionAgentSelected(Some("acp-codex".into())));
    assert_eq!(app.current_session_runtime().agent, None);
    app.agents_settings.entries.last_mut().unwrap().enabled = true;
    app.chat_view.chat.push(crate::app::models::ChatMessage {
        role: crate::app::models::ChatRole::User,
        content: "started".into(),
        model: None,
        think_timing: vec![],
        processing_timing: None,
    });
    let _ =
        super::update(&mut app, super::ChatMessage::SessionAgentSelected(Some("acp-codex".into())));
    assert_eq!(app.current_session_runtime().agent, None);
}

#[test]
fn agent_unified_selection_uninstalled_cli_preserves_draft() {
    let (mut app, _) = crate::app::App::new();
    app.current_session_runtime_mut().agent = Some("acp-codex".into());
    app.current_session_runtime_mut().acp_agent = Some("codex".into());
    app.current_session_runtime_mut().input_editor =
        iced::widget::text_editor::Content::with_text("不要丢失");
    let session_id = app.session_state.active_session_id.clone();
    let _ = super::update(
        &mut app,
        super::ChatMessage::AgentInstallationChecked {
            session_id,
            agent: Some("acp-codex".into()),
            backend: "codex".into(),
            query: Some("不要丢失".into()),
            result: Ok(std::collections::BTreeMap::from([("codex".into(), false)])),
        },
    );
    assert_eq!(app.current_session_runtime().input_editor.text(), "不要丢失");
    assert_eq!(app.current_session_runtime().agent.as_deref(), Some("acp-codex"));
    assert!(app.chat_view.chat.is_empty());
    assert_eq!(app.acp_settings.installed.get("codex"), Some(&false));
}

#[test]
fn agent_unified_selection_ignores_install_result_from_another_session() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("new-session".into());
    app.current_session_runtime_mut().agent = Some("acp-codex".into());
    app.current_session_runtime_mut().acp_agent = Some("codex".into());
    app.current_session_runtime_mut().input_editor =
        iced::widget::text_editor::Content::with_text("草稿");
    let _ = super::update(
        &mut app,
        super::ChatMessage::AgentInstallationChecked {
            session_id: Some("old-session".into()),
            agent: Some("acp-codex".into()),
            backend: "codex".into(),
            query: Some("草稿".into()),
            result: Ok(std::collections::BTreeMap::from([("codex".into(), true)])),
        },
    );
    assert_eq!(app.current_session_runtime().input_editor.text(), "草稿");
    assert!(app.chat_view.chat.is_empty());
    assert!(app.acp_settings.installed.is_empty());
}

#[test]
fn forced_agent_model_replaces_stale_draft_model_and_source_on_send() {
    use config_agent_profile::AgentRuntime;
    use vw_api_acp_model::acp_model_source::AcpModelSource;

    for agent_runtime in [AgentRuntime::Native, AgentRuntime::Acp { backend: "codex".into() }] {
        let (mut app, _) = crate::app::App::new();
        app.navigation_tabs.project_path = Some("/workspace".into());
        app.workspace_state.project_id = Some("workspace".into());
        app.agents_settings.config_ready = true;
        let main = app.agents_settings.entries.iter_mut().find(|entry| entry.key == "main").unwrap();
        main.runtime = agent_runtime;
        main.provider = "provider".into();
        main.model = "forced/model".into();
        main.force_model_selection = true;

        let runtime = app.current_session_runtime_mut();
        runtime.model = "provider/old-model".into();
        runtime.acp_model_source = AcpModelSource::CliLocal;
        runtime.input_editor = iced::widget::text_editor::Content::with_text("hello");

        assert_eq!(app.current_session_runtime().model, "provider/forced/model");

        super::send_current_session_input_checked(&mut app);
        let runtime = app.current_session_runtime();
        let request = runtime.request_lifecycle.active_agent_request.as_ref().unwrap();
        assert_eq!(request.model.as_deref(), Some("provider/forced/model"));
        assert_eq!(request.acp_model_source, AcpModelSource::SessionModel);
        assert_eq!(runtime.model, "provider/forced/model");
    }
}

#[test]
fn acp_model_source_ui_selection_preserves_native_and_provider_request_identity() {
    use vw_api_acp_model::acp_model_source::AcpModelSource;
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.project_path = Some("/workspace".into());
    app.workspace_state.project_id = Some("workspace".into());
    let runtime = app.current_session_runtime_mut();
    runtime.acp_agent = Some("claude".into());
    runtime.model = "provider/custom-model".into();
    runtime.input_editor = iced::widget::text_editor::Content::with_text("hello");

    super::update(&mut app, super::ChatMessage::AcpModelSourceSelected(AcpModelSource::CliLocal));
    confirm_pending_model_source(&mut app);
    assert!(app.current_session_runtime().acp_rebuild_required);
    super::send_current_session_input_checked(&mut app);
    let runtime = app.current_session_runtime();
    let request = runtime.request_lifecycle.active_agent_request.as_ref().unwrap();
    assert_eq!(request.acp_model_source, AcpModelSource::CliLocal);
    assert_eq!(request.acp_agent.as_deref(), Some("claude"));
    assert!(request.model.is_none());
    assert!(request.acp_force_new_session);

    app.current_session_runtime_mut().request_lifecycle.is_requesting = false;
    super::update(
        &mut app,
        super::ChatMessage::AcpModelSourceSelected(AcpModelSource::SessionModel),
    );
    super::update(&mut app, super::ChatMessage::ModelSelected("provider/other-model".into()));
    let runtime = app.current_session_runtime();
    assert_eq!(runtime.acp_model_source, AcpModelSource::CliLocal);
    assert_eq!(runtime.model, "provider/custom-model");
    assert!(runtime.acp_options_state.source_pending.is_none());
}

#[test]
fn acp_model_source_ui_cannot_change_during_an_active_request() {
    use vw_api_acp_model::acp_model_source::AcpModelSource;
    let (mut app, _) = crate::app::App::new();
    let runtime = app.current_session_runtime_mut();
    runtime.acp_agent = Some("claude".into());
    runtime.request_lifecycle.is_requesting = true;
    super::update(&mut app, super::ChatMessage::AcpModelSourceSelected(AcpModelSource::CliLocal));
    assert_eq!(app.current_session_runtime().acp_model_source, AcpModelSource::SessionModel);
}

#[test]
fn agent_config_cleanup_full_access_initializes_new_session_only() {
    let mut app = crate::app::App::new().0;
    app.agents_settings.config_ready = true;
    app.agents_settings
        .entries
        .iter_mut()
        .find(|e| e.key == "main")
        .unwrap()
        .defaults
        .full_access = true;
    assert!(app.current_session_full_access());
    assert!(app.current_session_runtime().full_access_enabled);
    app.current_session_runtime_mut();
    app.agents_settings
        .entries
        .iter_mut()
        .find(|e| e.key == "main")
        .unwrap()
        .defaults
        .full_access = false;
    assert!(app.current_session_runtime().full_access_enabled);
    app.session_state.active_session_id = Some("restored".into());
    app.session_state.sessions.push(session_info("restored", "old", "/tmp"));
    assert!(!app.current_session_full_access());
    assert!(!app.current_session_runtime().full_access_enabled);
    app.session_state.active_session_id = Some("new".into());
    assert!(!app.current_session_runtime().full_access_enabled);
    let _ = super::update(&mut app, super::ChatMessage::SessionAgentSelected(Some("main".into())));
    assert!(!app.current_session_runtime().full_access_enabled);
}

#[test]
fn full_access_toggle_is_remembered_for_new_llm_sessions() {
    let mut app = crate::app::App::new().0;
    app.agents_settings.config_ready = true;
    app.agents_settings
        .entries
        .iter_mut()
        .find(|e| e.key == "main")
        .unwrap()
        .defaults
        .full_access = true;
    let _ = super::update(&mut app, super::ChatMessage::SessionAgentSelected(Some("main".into())));
    assert!(app.current_session_runtime().full_access_enabled);
    let _ =
        crate::app::message::chat::update(&mut app, super::ChatMessage::ToggleFullAccessPermission);
    assert!(!app.current_session_full_access());
    assert!(!app.current_session_runtime().full_access_enabled);
    let _ = super::update(&mut app, super::ChatMessage::SessionAgentSelected(Some("main".into())));
    assert!(!app.current_session_runtime().full_access_enabled);
    app.session_state.active_session_id = Some("other-new-session".into());
    assert!(!app.current_session_runtime().full_access_enabled);
}

fn confirm_pending_model_source(app: &mut crate::app::App) {
    let runtime = app.current_session_runtime();
    let update = runtime.acp_options_state.source_pending.unwrap();
    let options = vw_api_acp_model::acp_session::AcpSessionOptions {
        acp_model_source: update.selection.source,
        selected_model: Some(update.selection.clone()),
        ..Default::default()
    };
    let _ = crate::app::message::chat::update(
        app,
        super::ChatMessage::AcpModelSourceSaved {
            session_id: app.session_state.active_session_id.clone().unwrap_or_else(|| "__empty__".into()),
            request_id: runtime.acp_options_state.source_request_id.unwrap(),
            project_path: app.navigation_tabs.project_path.clone(),
            update,
            result: Ok(options),
        },
    );
}

#[test]
fn session_entry_recommendations_select_original_index() {
    let mut app = crate::app::App::new().0;
    app.agents_settings.entries.iter_mut().find(|e| e.key == "main").unwrap().recommended_prompts =
        vec![" ".into(), "原始索引对应中文草稿".into()];
    app.session_state.input_popovers.recommended_prompt = true;
    super::update(&mut app, super::ChatMessage::AgentRecommendedPromptSelected(1));
    assert_eq!(app.current_session_runtime().input_editor.text(), "原始索引对应中文草稿");
    assert!(!app.session_state.input_popovers.recommended_prompt);
    assert!(!app.current_session_runtime().request_lifecycle.is_requesting);
    app.session_state.input_popovers.recommended_prompt = true;
    super::update(&mut app, super::ChatMessage::AgentRecommendedPromptSelected(0));
    assert_eq!(app.current_session_runtime().input_editor.text(), "原始索引对应中文草稿");
    assert!(!app.session_state.input_popovers.recommended_prompt);
}

#[test]
fn desktop_first_response_keeps_unanswered_session_out_of_history() {
    let (mut app, _task) = crate::app::App::new();
    app.workspace_state.project_id = Some("project-1".to_string());
    app.navigation_tabs.project_path = Some("/repo".to_string());

    super::start(
        &mut app,
        queue_item("首轮问题", crate::app::state::ChatSendBehavior::Queue),
        false,
    );

    let id = app.session_state.active_session_id.as_deref().expect("the draft needs a stable ID");
    assert!(app.session_state.sessions.iter().all(|session| session.id != id));
    assert!(app.workspace_state.project_sessions.values().flatten().all(|session| session.id != id));
    assert_eq!(app.chat_view.chat[0].content, "首轮问题");
}

#[test]
fn first_send_does_not_restore_submitted_input_after_project_reload() {
    let (mut app, _) = crate::app::App::new();
    app.workspace_state.project_id = Some("project-1".into());
    app.navigation_tabs.project_path = Some("/repo".into());
    app.agents_settings.config_ready = false;
    super::super::input::fill_new_chat_draft(&mut app, "首轮问题".into());
    app.model_settings.catalog_directory = crate::app::message::settings::model_catalog_directory(&app);
    app.model_settings.default_model = Some("fixture/default".into());

    super::update(&mut app, super::ChatMessage::SendPressed);

    assert!(app.session_state.active_session_id.is_some());
    assert_eq!(app.chat_view.chat[0].content, "首轮问题");
    assert!(app.current_session_runtime().input_editor.text().is_empty());

    app.reload_sessions_for_project(Some("/repo".into()));

    assert!(app.session_state.active_session_id.is_none());
    assert!(app.current_session_runtime().input_editor.text().is_empty());
    assert!(app.session_state.input_editor.text().is_empty());
    assert!(app.session_state.input_text.is_empty());
}

#[test]
fn desktop_first_response_failure_and_cancel_retry_on_the_same_id_until_success() {
    use crate::app::state::ChatSendBehavior::Queue;

    let (mut app, _) = crate::app::App::new();
    app.workspace_state.project_id = Some("project-1".into());
    app.navigation_tabs.project_path = Some("/repo".into());

    super::start(&mut app, queue_item("first attempt", Queue), false);
    let session_id = app.session_state.active_session_id.clone().unwrap();
    let first_request = app.session_state.agent_stream_id;
    super::stream::update(
        &mut app,
        super::ChatMessage::AgentStreamError(
            first_request,
            "未找到模型：deepseek/deepseek-flash".into(),
        ),
    );
    assert!(!app.current_session_is_requesting());
    assert!(
        app.chat_view.chat.iter().any(|message| message.content == "未找到模型：deepseek/deepseek-flash")
    );
    assert!(app.current_session_runtime().stream_save.dirty_records.is_empty());
    assert!(app.session_state.sessions.is_empty());

    super::start(&mut app, queue_item("second attempt", Queue), false);
    let second_request = app.session_state.agent_stream_id;
    assert_ne!(first_request, second_request);
    assert_eq!(app.session_state.active_session_id.as_deref(), Some(session_id.as_str()));
    assert!(!app.current_session_runtime().request_lifecycle.active_agent_request.unwrap().history.is_empty());
    assert_eq!(app.chat_view.chat[0].content, "first attempt");
    assert!(app.chat_view.chat.iter().any(|m| m.content == "second attempt"));

    super::update(&mut app, super::ChatMessage::CancelPressed);
    assert!(app.current_session_is_requesting(), "wait for the original request's terminal");
    super::stream::update(&mut app, super::ChatMessage::AgentStreamCancelled(second_request, None));
    assert!(!app.current_session_is_requesting());
    assert!(app.session_state.sessions.is_empty());
    assert!(app.current_session_runtime().stream_save.dirty_records.is_empty());

    super::start(&mut app, queue_item("third attempt", Queue), false);
    let request = app.current_session_runtime().request_lifecycle.active_agent_request.unwrap();
    assert_eq!(request.session, session_id);
    assert!(!request.history.is_empty());
    assert_eq!(app.chat_view.chat[0].content, "first attempt");
    assert!(app.chat_view.chat.iter().any(|m| m.content == "second attempt"));
    assert!(app.chat_view.chat.iter().any(|m| m.content == "third attempt"));

    super::stream::update(
        &mut app,
        super::ChatMessage::AgentStreamDelta(request.id, "successful answer".into()),
    );
    super::stream::update(
        &mut app,
        super::ChatMessage::DraftResponseReloaded {
            id: request.id,
            usage: Default::default(),
            assistant_message_id: Some("assistant-id".into()),
            parent_message_id: Some("user-id".into()),
            publication: Some(Box::new(super::stream::draft::publication_fixture(
                session_info(&session_id, "", "/repo"),
                session_ui_types::ChatSessionMeta {
                    id: session_id.clone(),
                    title: String::new(),
                    updated_ms: 20,
                    message_count: 2,
                    call_count: 0,
                    last_content: Some("third attempt".into()),
                },
            ))),
        },
    );
    assert!(!app.current_session_is_requesting());
    assert_eq!(app.session_state.active_session_id.as_deref(), Some(session_id.as_str()));
    assert_eq!(app.session_state.sessions.len(), 1);
    assert_eq!(app.session_state.sessions[0].id, session_id);
    assert!(app.session_state.sessions[0].title.is_empty());
    assert_eq!(app.session_state.session_previews[&session_id], "third attempt");
    assert_eq!(app.chat_view.chat.last().unwrap().content, "successful answer");
}

#[test]
fn session_history_survives_failed_publication_lookup_and_multiple_followups() {
    use crate::app::state::ChatSendBehavior::Queue;
    let (mut app, _) = crate::app::App::new();
    app.workspace_state.project_id = Some("project-1".into());
    app.navigation_tabs.project_path = Some("/repo".into());
    for turn in 0..3 {
        super::start(&mut app, queue_item(&format!("question {turn}"), Queue), false);
        let request = app.current_session_runtime().request_lifecycle.active_agent_request.unwrap();
        assert_eq!(request.history.len(), turn * 2);
        super::stream::update(
            &mut app,
            super::ChatMessage::AgentStreamDelta(request.id, format!("answer {turn}")),
        );
        super::stream::update(
            &mut app,
            super::ChatMessage::DraftResponseReloaded {
                id: request.id,
                usage: Default::default(),
                assistant_message_id: Some(format!("assistant-{turn}")),
                parent_message_id: Some(format!("user-{turn}")),
                publication: None,
            },
        );
        assert_eq!(app.chat_view.chat.len(), (turn + 1) * 2);
        assert_eq!(app.chat_view.chat[0].content, "question 0");
        assert_eq!(app.chat_view.chat[1].content, "answer 0");
    }
}

#[test]
fn session_history_missing_background_cache_does_not_start_an_empty_continuation() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.project_path = Some("/repo".into());
    app.session_state.sessions = vec![session_info("existing", "Existing", "/repo")];
    app.session_state.active_session_id = Some("active".into());
    app.chat_view.chat = vec![chat_message(crate::app::models::ChatRole::User, "keep active")];
    super::send_to_existing_session(&mut app, "existing".into(), "next question".into());
    assert!(app.get_session_runtime("existing").request_lifecycle.active_agent_request.is_none());
    assert!(app.cached_chat_messages("existing").is_none());
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("active"));
    assert_eq!(app.chat_view.chat[0].content, "keep active");
}

#[test]
fn session_history_loaded_before_background_send_preserves_prior_turns() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.project_path = Some("/repo".into());
    app.session_state.sessions = vec![session_info("existing", "Existing", "/repo")];
    app.session_state.active_session_id = Some("active".into());
    app.chat_view.chat = vec![chat_message(crate::app::models::ChatRole::User, "keep active")];
    let history = vec![
        chat_message(crate::app::models::ChatRole::User, "previous question"),
        chat_message(crate::app::models::ChatRole::Assistant, "previous answer"),
    ];
    let loaded = crate::app::models::ChatSession {
        id: "existing".into(),
        title: "Existing".into(),
        messages: history.clone(),
        message_ids: vec![Some("user-1".into()), Some("assistant-1".into())],
        calls: vec![],
        steps: vec![],
        created_ms: 1,
        updated_ms: 2,
    };
    super::update(
        &mut app,
        super::ChatMessage::SessionSendHistoryLoaded {
            session_id: "existing".into(),
            input: "next question".into(),
            result: Ok(Box::new(loaded)),
        },
    );
    let request = app.get_session_runtime("existing").request_lifecycle.active_agent_request.unwrap();
    assert_eq!(request.history, history);
    assert_eq!(request.query, "next question");
    assert_eq!(app.cached_chat_messages("existing").unwrap().len(), 4);
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("active"));
    assert_eq!(app.chat_view.chat[0].content, "keep active");
}

#[test]
fn session_history_load_failure_does_not_send_or_replace_active_history() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("active".into());
    app.chat_view.chat = vec![chat_message(crate::app::models::ChatRole::User, "keep active")];
    super::update(
        &mut app,
        super::ChatMessage::SessionSendHistoryLoaded {
            session_id: "existing".into(),
            input: "next question".into(),
            result: Err("offline".into()),
        },
    );
    assert!(app.get_session_runtime("existing").request_lifecycle.active_agent_request.is_none());
    assert!(app.cached_chat_messages("existing").is_none());
    assert_eq!(app.chat_view.chat[0].content, "keep active");
}

#[test]
fn session_history_pending_foreground_load_blocks_send_without_clearing_input() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("existing".into());
    app.chat_view.active_session_view_state.ui_preparing = true;
    app.chat_view.active_session_view_state.base_ready = false;
    app.current_session_runtime_mut().input_editor =
        iced::widget::text_editor::Content::with_text("next question");
    super::update(&mut app, super::ChatMessage::SendPressed);
    assert!(app.current_session_runtime().request_lifecycle.active_agent_request.is_none());
    assert!(app.chat_view.chat.is_empty());
    assert_eq!(app.current_session_runtime().input_editor.text(), "next question");
}

#[test]
fn queue_guide_preserves_draft_history_across_repeated_handoffs() {
    use crate::app::state::ChatSendBehavior::Queue;
    let (mut app, _) = crate::app::App::new();
    app.workspace_state.project_id = Some("project-1".into());
    app.navigation_tabs.project_path = Some("/repo".into());
    super::start(&mut app, queue_item("original question", Queue), false);
    let session_id = app.session_state.active_session_id.clone().unwrap();

    for (index, (query, delta)) in
        [("first guidance", "first partial"), ("second guidance", "second partial")].into_iter().enumerate()
    {
        let request_id = app.current_session_runtime().request_lifecycle.active_agent_request.unwrap().id;
        super::stream::update(
            &mut app,
            super::ChatMessage::AgentStreamDelta(request_id, delta.into()),
        );
        super::dispatch_queue_item(&mut app, queue_item(query, Queue));
        super::update(&mut app, super::ChatMessage::QueueGuide(0));
        assert_eq!(app.current_session_runtime().request_lifecycle.active_agent_request.unwrap().id, request_id);
        assert!(app.current_session_runtime().stream_save.dirty_records.is_empty());
        let user_id = format!("user-{index}");
        let assistant_id = format!("assistant-{index}");
        super::stream::update(
            &mut app,
            super::ChatMessage::AgentStreamCancelled(request_id, Some((assistant_id.clone(), user_id.clone()))),
        );
        assert_eq!(app.session_state.active_session_id.as_ref(), Some(&session_id));
        assert_eq!(app.chat_view.chat[0].content, "original question");
        assert!(app.chat_view.chat.iter().any(|message| message.content.contains(delta)));
        let request = app.current_session_runtime().request_lifecycle.active_agent_request.unwrap();
        assert_eq!(request.history[0].content, "original question");
        assert!(request.history.iter().any(|message| message.content.contains(delta)));
        assert_eq!(request.query, query);
        assert_eq!(app.chat_view.chat.len(), app.chat_view.chat_message_ids.len());
        assert_eq!(app.chat_view.chat_message_ids[index * 2], Some(user_id));
        assert_eq!(app.chat_view.chat_message_ids[index * 2 + 1], Some(assistant_id));
    }
    assert_eq!(app.chat_view.chat.len(), 6);
    assert_eq!(app.chat_view.chat[2].content, "first guidance");
    assert_eq!(app.chat_view.chat[4].content, "second guidance");
}

#[test]
fn selecting_acp_agent_uses_its_configured_default_model() {
    use config_agent_profile::{AgentDefault, AgentDefaults, AgentModelReference, AgentRuntime};

    let (mut app, _) = crate::app::App::new();
    app.current_session_runtime_mut().model = "previous/model".into();
    app.agents_settings.entries.push(
        crate::app::state::DelegateAgentSettingsEntry::from_config(
            "managed-agent",
            Some(config_agent::AgentDefinitionConfig {
                runtime: AgentRuntime::Acp { backend: "codex".into() },
                defaults: AgentDefaults {
                    model: AgentDefault::Fixed(AgentModelReference {
                        provider: "configured".into(),
                        model: "models/local".into(),
                    }),
                    ..Default::default()
                },
                ..Default::default()
            }),
        ),
    );

    let _ = super::update(
        &mut app,
        super::ChatMessage::SessionAgentSelected(Some("managed-agent".into())),
    );

    let runtime = app.current_session_runtime();
    assert_eq!(runtime.acp_agent.as_deref(), Some("codex"));
    assert_eq!(runtime.model, "configured/models/local");

}

#[test]
fn fork_selection_ui_switches_engines_preserving_history_and_input() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("fork".into());
    app.navigation_tabs.project_path = Some("/repo".into());
    app.chat_view.chat = vec![
        chat_message(crate::app::models::ChatRole::User, "继承问题"),
        chat_message(crate::app::models::ChatRole::Assistant, "继承回答"),
    ];
    app.session_state.files = vec!["/repo/file.txt".into()];
    app.current_session_runtime_mut().fork_execution_started = Some(false);
    app.current_session_runtime_mut().input_editor =
        iced::widget::text_editor::Content::with_text("分叉输入");
    for backend in ["claude", "codex"] {
        app.agents_settings.entries.push(
            crate::app::state::DelegateAgentSettingsEntry::from_config(
                &format!("acp-{backend}"),
                Some(config_agent::AgentDefinitionConfig {
                    runtime: config_agent_profile::AgentRuntime::Acp { backend: backend.into() },
                    ..Default::default()
                }),
            ),
        );
        let _ = super::update(
            &mut app,
            super::ChatMessage::SessionAgentSelected(Some(format!("acp-{backend}"))),
        );
        assert_eq!(app.current_session_runtime().acp_agent.as_deref(), Some(backend));
        let request_id = app.current_session_runtime().acp_options_state.source_request_id.unwrap();
        let _ = crate::app::message::chat::update(
            &mut app,
            super::ChatMessage::AcpSourceLoaded {
                session_id: "fork".into(),
                request_id,
                agent: backend.into(),
                result: Ok(Default::default()),
            },
        );
        let _ = super::update(&mut app, super::ChatMessage::SessionToolSelectorReset);
        assert_eq!(
            app.current_session_runtime().agent.as_deref(),
            Some(format!("acp-{backend}").as_str())
        );
    }
    let _ = super::update(&mut app, super::ChatMessage::SessionAgentSelected(None));
    assert_eq!(app.current_session_runtime().acp_agent, None);
    assert_eq!(app.chat_view.chat.len(), 2);
    assert_eq!(app.current_session_runtime().input_editor.text(), "分叉输入");
    assert_eq!(app.session_state.files, ["/repo/file.txt"]);
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some("/repo"));
    app.current_session_runtime_mut().fork_execution_started = Some(true);
    let _ = super::update(
        &mut app,
        super::ChatMessage::SessionAgentSelected(Some("acp-claude".into())),
    );
    assert_eq!(app.current_session_runtime().acp_agent, None);
}

#[test]
fn fork_selection_ui_first_send_uses_latest_agent_source_and_history() {
    use vw_api_acp_model::acp_model_source::AcpModelSource;
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("fork".into());
    app.navigation_tabs.project_path = Some("/repo".into());
    app.session_state.sessions = vec![session_info("fork", "fork", "/repo")];
    app.chat_view.chat = vec![
        chat_message(crate::app::models::ChatRole::User, "继承问题"),
        chat_message(crate::app::models::ChatRole::Assistant, "继承回答"),
    ];
    let runtime = app.current_session_runtime_mut();
    runtime.fork_execution_started = Some(false);
    runtime.agent = Some("acp-codex".into());
    runtime.acp_agent = Some("codex".into());
    runtime.acp_model_source = AcpModelSource::CliLocal;
    runtime.input_editor = iced::widget::text_editor::Content::with_text("新问题");
    let _ = super::update(
        &mut app,
        super::ChatMessage::AgentInstallationChecked {
            session_id: Some("fork".into()),
            agent: Some("acp-codex".into()),
            backend: "codex".into(),
            query: Some("新问题".into()),
            result: Ok(std::collections::BTreeMap::from([("codex".into(), true)])),
        },
    );
    let request = app.current_session_runtime().request_lifecycle.active_agent_request.unwrap();
    assert_eq!(request.agent.as_deref(), Some("acp-codex"));
    assert_eq!(request.acp_agent.as_deref(), Some("codex"));
    assert_eq!(request.acp_model_source, AcpModelSource::CliLocal);
    assert_eq!(request.model, None);
    assert_eq!(request.history.len(), 2);
    assert_eq!(request.history[0].content, "继承问题");
    assert_eq!(request.query, "新问题");
    let _ = super::update(&mut app, super::ChatMessage::CancelPressed);
    assert!(app.current_session_has_started());
    let _ = super::update(&mut app, super::ChatMessage::SessionAgentSelected(None));
    assert_eq!(app.current_session_runtime().acp_agent.as_deref(), Some("codex"));
}

#[test]
fn fork_selection_ui_source_save_pending_blocks_send_and_started_changes() {
    use vw_api_acp_model::acp_model_source::AcpModelSource;
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("fork".into());
    app.current_session_runtime_mut().fork_execution_started = Some(false);
    app.current_session_runtime_mut().acp_agent = Some("claude".into());
    app.current_session_runtime_mut().input_editor =
        iced::widget::text_editor::Content::with_text("保留输入");
    let _ = super::update(
        &mut app,
        super::ChatMessage::AcpModelSourceSelected(AcpModelSource::CliLocal),
    );
    assert!(app.current_session_runtime().acp_options_state.source_pending.is_some());
    let _ = super::update(&mut app, super::ChatMessage::SendPressed);
    assert!(app.current_session_runtime().request_lifecycle.active_agent_request.is_none());
    let _ = super::update(
        &mut app,
        super::ChatMessage::AgentInstallationChecked {
            session_id: Some("fork".into()),
            agent: None,
            backend: "claude".into(),
            query: Some("保留输入".into()),
            result: Ok(std::collections::BTreeMap::from([("claude".into(), true)])),
        },
    );
    assert!(app.current_session_runtime().request_lifecycle.active_agent_request.is_none());
    assert_eq!(app.current_session_runtime().input_editor.text(), "保留输入");
    app.current_session_runtime_mut().acp_options_state.source_pending = None;
    app.current_session_runtime_mut().fork_execution_started = Some(true);
    let _ = super::update(
        &mut app,
        super::ChatMessage::AcpModelSourceSelected(AcpModelSource::CliLocal),
    );
    assert!(app.current_session_runtime().acp_options_state.source_pending.is_none());
}

#[test]
fn acp_linux_desktop_failed_capability_refresh_clears_stale_support() {
    use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};

    let (mut app, _) = crate::app::App::new();
    let runtime = app.get_session_runtime_mut("__empty__");
    runtime.acp_agent = Some("codex".into());
    runtime.acp_model_source = AcpModelSource::CliLocal;
    runtime.acp_options_state.pending = true;
    runtime.acp_options_state.source_request_id = Some(2);
    let options = &mut runtime.acp_options_state.options;
    options.model_source_capabilities = vec![AcpModelSourceCapability::Supported {
        source: AcpModelSource::SessionModel,
    }];
    options.verified_cli_release = Some("1.2.3".into());
    options.verified_platform = Some("Linux x86_64".into());

    let failed = |request_id| super::ChatMessage::AcpSourceLoaded {
        session_id: "__empty__".into(),
        request_id,
        agent: "codex".into(),
        result: Err("gateway unavailable".into()),
    };
    let _ = crate::app::message::chat::update(&mut app, failed(1));
    let runtime = app.get_session_runtime_mut("__empty__");
    assert!(runtime.acp_options_state.pending);
    assert_eq!(runtime.acp_options_state.options.model_source_capabilities.len(), 1);

    let _ = crate::app::message::chat::update(&mut app, failed(2));
    let runtime = app.get_session_runtime_mut("__empty__");
    assert!(!runtime.acp_options_state.pending);
    assert_eq!(runtime.acp_options_state.source_request_id, None);
    assert!(runtime.acp_options_state.options.model_source_capabilities.is_empty());
    assert_eq!(runtime.acp_options_state.options.verified_cli_release, None);
    assert_eq!(runtime.acp_options_state.options.verified_platform, None);
    assert_eq!(runtime.acp_model_source, AcpModelSource::CliLocal);
}

#[test]
fn fork_selection_ui_discards_previous_agent_source_result() {
    use vw_api_acp_model::{
        acp_model_source::AcpModelSource, acp_session::AcpSessionOptions,
    };
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("fork".into());
    let runtime = app.current_session_runtime_mut();
    runtime.fork_execution_started = Some(false);
    runtime.acp_agent = Some("codex".into());
    runtime.acp_options_state.pending = true;
    runtime.acp_options_state.source_request_id = Some(2);
    let _ = crate::app::message::chat::update(
        &mut app,
        super::ChatMessage::AcpSourceLoaded {
            session_id: "fork".into(),
            request_id: 1,
            agent: "claude".into(),
            result: Ok(AcpSessionOptions {
                acp_model_source: AcpModelSource::CliLocal,
                ..Default::default()
            }),
        },
    );
    assert_eq!(app.current_session_runtime().acp_model_source, AcpModelSource::SessionModel);
    assert!(app.current_session_runtime().acp_options_state.pending);
}

#[test]
fn fork_selection_ui_ignores_stale_source_after_returning_to_same_agent() {
    use vw_api_acp_model::{
        acp_model_source::AcpModelSource, acp_session::AcpSessionOptions,
    };
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("fork".into());
    let runtime = app.current_session_runtime_mut();
    runtime.fork_execution_started = Some(false);
    runtime.acp_agent = Some("claude".into());
    runtime.acp_options_state.pending = true;
    runtime.acp_options_state.source_request_id = Some(2);
    let _ = crate::app::message::chat::update(
        &mut app,
        super::ChatMessage::AcpSourceLoaded {
            session_id: "fork".into(),
            request_id: 1,
            agent: "claude".into(),
            result: Ok(AcpSessionOptions {
                acp_model_source: AcpModelSource::CliLocal,
                ..Default::default()
            }),
        },
    );
    assert_eq!(app.current_session_runtime().acp_model_source, AcpModelSource::SessionModel);
    assert_eq!(app.current_session_runtime().acp_options_state.source_request_id, Some(2));
    assert!(app.current_session_runtime().acp_options_state.pending);
}

#[test]
fn fork_selection_ui_closed_modal_waits_for_owned_options_read() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("fork".into());
    let runtime = app.current_session_runtime_mut();
    runtime.fork_execution_started = Some(false);
    runtime.acp_agent = Some("claude".into());
    let _ = crate::app::message::chat::update(&mut app, super::ChatMessage::AcpOptionsOpen);
    assert!(app.current_session_runtime().acp_options_state.pending);
    let _ = crate::app::message::chat::update(&mut app, super::ChatMessage::AcpOptionsClose);
    assert!(!app.current_session_runtime().acp_options_state.open);
    let _ = super::update(&mut app, super::ChatMessage::SessionAgentSelected(None));
    assert_eq!(app.current_session_runtime().acp_agent.as_deref(), Some("claude"));
    let _ = crate::app::message::chat::update(
        &mut app,
        super::ChatMessage::AcpOptionsLoaded {
            session_id: "fork".into(),
            result: Ok(Default::default()),
        },
    );
    let _ = super::update(&mut app, super::ChatMessage::SessionAgentSelected(None));
    assert_eq!(app.current_session_runtime().acp_agent, None);
}

#[test]
fn collab_29_edit_restores_tags_and_cancel_keeps_subscription_until_terminal() {
    use crate::app::state::ChatSendBehavior;
    use desktop_session::message::chat::send_input::{SendInputEffect, prepare_send_input};
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("s1".into());
    app.session_state.sessions = vec![session_info("s1", "Session", "/repo")];
    let runtime = app.get_session_runtime_mut("s1");
    runtime.input_editor = iced::widget::text_editor::Content::with_text("请@甲 看图");
    runtime.collaboration = session_ui_types::CollaborationDraft::restore(
        session_ui_types::CollaborationDraftSnapshot {
            body: runtime.input_editor.text(),
            mentions: vec![vw_api_session::CollaborationMention {
                key: "a".into(),
                label: "@甲".into(),
                start: 3,
                end: 7,
            }],
            ..Default::default()
        },
    )
    .unwrap();
    let SendInputEffect::Send(item) = prepare_send_input(
        runtime,
        &mut vec!["图.png".into()],
        Some("/repo".into()),
        None,
        false,
        ChatSendBehavior::Queue,
        1,
    ) else {
        panic!()
    };
    runtime.request_lifecycle.queue.push(item.clone());
    runtime.clear_input();
    super::update(&mut app, super::ChatMessage::QueueEdit(0));
    assert_eq!(app.session_state.files, ["图.png"]);
    let runtime = app.get_session_runtime_mut("s1");
    assert_eq!(runtime.collaboration.mentions()[0].key, "a");
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.active_agent_request = Some(std::sync::Arc::new(item.into_request(
        41,
        "s1".into(),
        "请@甲 看图".into(),
        vec![],
        None,
    )));
    app.navigation_tabs.project_path = Some("/other".into());
    let stop = super::update(&mut app, super::ChatMessage::CancelPressed);
    assert_eq!(stop.units(), 1);
    assert_eq!(
        app.get_session_runtime("s1").request_lifecycle.pending_collaboration_stop,
        Some(41)
    );
    let active =
        app.get_session_runtime("s1").request_lifecycle.active_agent_request.clone().unwrap();
    assert_eq!(active.root.as_deref(), Some("/repo"));
    super::reset_runtime_history_snapshots(&mut app, "s1", &[]);
    assert!(app.get_session_runtime("s1").request_lifecycle.active_agent_request.is_none());
}

#[test]
fn collab_29_first_parent_is_bound_once_and_late_events_cannot_follow_navigation() {
    use super::ChatMessage;
    use crate::app::state::ChatSendBehavior;
    use desktop_session::message::chat::send_input::{SendInputEffect, prepare_send_input};
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("local".into());
    let runtime = app.get_session_runtime_mut("local");
    runtime.input_editor = iced::widget::text_editor::Content::with_text("/collab 请审阅");
    let SendInputEffect::Send(mut item) = prepare_send_input(
        runtime,
        &mut vec![],
        Some("/repo".into()),
        None,
        false,
        ChatSendBehavior::Queue,
        1,
    ) else {
        panic!()
    };
    let send = item.collaboration.as_mut().unwrap();
    assert_eq!(send.mode, vw_api_session::CollaborationMode::Plan);
    send.new_parent = true;
    desktop_session::message::chat::lifecycle::initialize_draft(runtime, "/repo".into(), 0);
    let req = item.into_request(45, "local".into(), "/collab 请审阅".into(), vec![], None);
    let rpc = crate::app::impls::desktop_stream_request_id(&req);
    runtime.request_lifecycle.active_agent_request = Some(std::sync::Arc::new(req));
    let event = |parent: &str, seq: u64| {
        let snapshot =
            serde_json::from_value::<vw_api_session::CollaborationSnapshot>(serde_json::json!({
                "request_id":rpc, "parent_session_id":parent, "parent_message_id":"m",
                "run_id":"run", "seq":seq, "plan_version":1, "status":"running",
                "created_at_ms":1, "updated_at_ms":seq, "summary":"", "actions":[], "attempts":[]
            }))
            .unwrap();
        ChatMessage::AgentCollaboration(45, snapshot.into())
    };
    super::stream::update(&mut app, event("server", 1));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("server"));
    app.session_state.active_session_id = Some("elsewhere".into());
    super::stream::update(&mut app, event("elsewhere", 2));
    assert_eq!(
        app.get_session_runtime("server").request_lifecycle.collaboration_runs[&45].run.seq,
        1
    );
    super::reset_runtime_history_snapshots(&mut app, "server", &[]);
    super::stream::update(&mut app, event("server", 3));
    assert!(app.get_session_runtime("server").request_lifecycle.collaboration_runs.is_empty());
    assert!(app.get_session_runtime("elsewhere").request_lifecycle.collaboration_runs.is_empty());
}
