#[test]
fn test_module_is_wired() {
    let module = module_path!();

    assert!(module.ends_with("open_tests"));
}

fn app() -> crate::app::App {
    crate::app::App::new().0
}

#[test]
fn work_space_switch_carries_chat_and_input_draft_into_a_new_session() {
    let mut app = app();
    app.navigation_tabs.project_path = Some("/workspace/alpha".to_string());
    app.session_state.active_session_id = Some("session-1".to_string());
    app.chat_view.chat.push(crate::app::models::ChatMessage {
        role: crate::app::models::ChatRole::User,
        content: "保留这段聊天".to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    });
    app.get_session_runtime_mut("session-1").input_editor =
        iced::widget::text_editor::Content::with_text("未发送草稿");

    let task = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SwitchWorkSpacePressed(
            "/workspace/beta".to_string(),
        ),
    );

    assert!(task.is_some());
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some("/workspace/beta"));
    assert!(app.session_state.active_session_id.is_none());
    assert_eq!(app.chat_view.chat.len(), 1);
    assert_eq!(app.chat_view.chat[0].content, "保留这段聊天");
    assert_eq!(app.current_session_runtime().input_editor.text(), "未发送草稿");
}

async fn collect_task_messages(task: iced::Task<crate::app::Message>) -> Vec<crate::app::Message> {
    use iced_runtime::futures::futures::StreamExt;

    let Some(mut stream) = iced_runtime::task::into_stream(task.collect()) else {
        return Vec::new();
    };
    while let Some(action) = stream.next().await {
        if let iced_runtime::Action::Output(messages) = action {
            return messages;
        }
    }
    Vec::new()
}

fn recent_project_meta(
    path: &str,
    session_auto_refresh: bool,
    session_refresh_interval_seconds: u64,
) -> crate::app::state::RecentProjectMeta {
    crate::app::state::RecentProjectMeta {
        path: path.to_string(),
        name: "Project".to_string(),
        task_board_settings: None,
        session_auto_refresh,
        session_refresh_interval_seconds,
        icon: None,
        icon_color: None,
        worktree_start_command: None,
    }
}

fn loaded_project_info(
    project_path: &str,
    updated: u64,
    current_branch: Option<&str>,
) -> crate::app::message::project::LoadedProjectInfo {
    crate::app::message::project::LoadedProjectInfo {
        project_path: project_path.to_string(),
        info: project_types::Info {
            id: "project-id".to_string(),
            worktree: project_path.to_string(),
            vcs: Some(project_types::Vcs::Git),
            name: Some("Project".to_string()),
            icon: None,
            commands: None,
            time: project_types::TimeInfo { created: 1, updated, initialized: None },
            sandboxes: Vec::new(),
        },
        current_branch: current_branch.map(str::to_string),
    }
}

fn session_info(id: &str, additions: i64, deletions: i64) -> session_info::Info {
    session_info::Info {
        id: id.to_string(),
        slug: id.to_string(),
        project_id: "project".to_string(),
        directory: "/tmp/project".to_string(),
        parent_id: None,
        summary: Some(session_info::Summary {
            additions,
            deletions,
            files: 1,
            diffs: None,
        }),
        share: None,
        title: id.to_string(),
        version: "1".to_string(),
        time: session_info::TimeInfo {
            created: 1,
            updated: 1,
            compacting: None,
            archived: None,
        },
        permission: None,
        fork_execution_started: None,
        revert: None,
    }
}

fn chat_message(content: &str) -> crate::app::models::ChatMessage {
    crate::app::models::ChatMessage {
        role: crate::app::models::ChatRole::User,
        content: content.to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    }
}

#[test]
fn project_tab_restores_its_chat_and_ignores_a_previous_visit() {
    use crate::app::message::{ProjectMessage, ViewMessage};
    use crate::app::{AppTab, Message, Screen};

    let mut app = app();
    let a = "/tmp/project";
    let b = "/tmp/other-project";
    for (id, path) in [("a", a), ("b", b)] {
        app.navigation_tabs.open_tabs.push(AppTab {
            id: id.into(),
            title: id.into(),
            screen: Screen::Project,
            project_path: Some(path.into()),
        });
    }
    let select = |app: &mut crate::app::App, id: &str| {
        let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected(id.into()))));
        app.session_state.session_view_cache.navigation_generation
    };
    let session = session_info("session-a", 0, 0);
    let _ = select(&mut app, "a");
    let _ = super::open_project_session(
        &mut app,
        a.into(),
        session.id.clone(),
        Some(session.clone()),
        None,
    );
    app.chat_view.chat = vec![chat_message("original conversation")];
    app.chat_view.chat_message_ids = vec![None];
    app.chat_view.active_session_view_state.ui_preparing = false;

    let _ = select(&mut app, "b");
    assert!(app.session_state.active_session_id.is_none());
    let first_return = select(&mut app, "a");
    let _ = app.update(Message::View(Box::new(ViewMessage::GoHome)));
    let second_return = select(&mut app, "a");

    let gateway_user_generation = app.session_state.gateway_user_generation;
    let bootstrap = |generation| Message::Project(Box::new(ProjectMessage::SessionBootstrapLoaded {
        gateway_user_generation,
        restore_tab_at_generation: Some(generation),
        project_path: Some(a.into()),
        result: Ok(vec![session.clone()]),
        previews: Default::default(),
        archived_session_ids: Default::default(),
    }));
    let _ = app.update(bootstrap(first_return));
    assert!(app.session_state.active_session_id.is_none());

    let _ = app.update(bootstrap(second_return));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("session-a"));
    assert_eq!(app.chat_view.chat[0].content, "original conversation");
}

fn ui_store_session(id: &str, message_ids: Vec<Option<String>>) -> crate::app::models::ChatSession {
    crate::app::models::ChatSession {
        id: id.to_string(),
        title: "History".to_string(),
        messages: vec![chat_message("loaded history")],
        message_ids,
        calls: Vec::new(),
        steps: Vec::new(),
        created_ms: 1,
        updated_ms: 2,
    }
}







#[tokio::test(flavor = "multi_thread")]
async fn recent_hover_uses_cached_sessions_without_scheduling_gateway_load() {
    let mut app = app();
    let path = "/tmp/cached-project".to_string();
    app.workspace_state.project_sessions.insert(path.clone(), Vec::new());

    let task = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::RecentHovered(Some(path.clone())),
    )
    .expect("recent hover should return a task");
    let messages = collect_task_messages(task).await;

    assert_eq!(app.workspace_state.hovered_recent_project, Some(path.clone()));
    assert!(!app.workspace_state.project_sessions_loading.contains(&path));
    assert!(messages.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn repeated_recent_hover_does_not_reload_active_session_todos() {
    let mut app = app();
    let path = "/tmp/cached-project".to_string();
    app.workspace_state.project_sessions.insert(path.clone(), Vec::new());
    app.workspace_state.hovered_recent_project = Some(path.clone());

    let task = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::RecentHovered(Some(path)),
    )
    .expect("repeated recent hover should return a task");
    let messages = collect_task_messages(task).await;

    assert!(messages.is_empty(), "repeated hover emitted {messages:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn recent_hover_none_clears_hover_without_scheduling_todo_refresh() {
    let mut app = app();
    app.workspace_state.hovered_recent_project = Some("/tmp/project".to_string());

    let task =
        super::handle(&mut app, crate::app::message::project::ProjectMessage::RecentHovered(None))
            .expect("recent hover should return a task");
    let messages = collect_task_messages(task).await;

    assert!(app.workspace_state.hovered_recent_project.is_none());
    assert!(messages.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn open_requesting_session_prepares_restored_cached_state() {
    let mut app = app();
    let previous_scroll_id = app.chat_view.chat_scroll_id.clone();
    let mut target = session_info("target", 1, 1);
    target.directory = "/tmp/known-project".to_string();
    app.session_state.sessions = vec![target];
    app.navigation_tabs.project_path = Some("/tmp/known-project".to_string());
    app.session_state.active_session_id = Some("previous".to_string());
    app.chat_view.chat = vec![chat_message("previous chat")];
    app.chat_view.chat_message_ids = vec![Some("previous-message".to_string())];
    app.chat_view.usage.input_tokens = 99;
    app.chat_view.active_session_view_state.updated_ms = 42;
    app.chat_view.active_session_view_state.base_ready = true;
    app.get_session_runtime_mut("target").request_lifecycle.is_requesting = true;
    app.store_session_chat_snapshot(
        "target".to_string(),
        crate::app::session::shared_chat_messages(vec![chat_message("cached target chat")]),
        vec![Some("target-message".to_string())],
    );

    let task = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::OpenProjectSessionPressed(
            "/tmp/stale-project".to_string(),
            "target".to_string(),
        ),
    );

    let messages = collect_task_messages(task.expect("session open should return a task")).await;
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some("/tmp/known-project"));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("target"));
    assert_eq!(app.chat_view.chat.len(), 1);
    assert_eq!(app.chat_view.chat[0].content, "cached target chat");
    assert_eq!(app.chat_view.chat_message_ids, vec![Some("target-message".to_string())]);
    assert_eq!(app.chat_view.usage, crate::app::models::TokenUsage::default());
    assert_eq!(app.chat_view.active_session_view_state.updated_ms, 0);
    assert!(app.chat_view.active_session_view_state.ui_preparing);
    assert!(!app.chat_view.active_session_view_state.base_ready);
    assert_ne!(app.chat_view.chat_scroll_id, previous_scroll_id);

    let prepared = messages
        .into_iter()
        .find(|message| {
            matches!(
                message,
                crate::app::Message::Project(__inner)
             if matches!(__inner.as_ref(), crate::app::message::project::ProjectMessage::SessionUiPrepared { .. }))
        })
        .expect("requesting cache should schedule local UI preparation");
    let crate::app::Message::Project(prepared) = prepared else {
        unreachable!("matched project message above");
    };
    super::super::lifecycle::handle(&mut app, *prepared);

    assert!(!app.chat_view.active_session_view_state.ui_preparing);
    assert!(app.chat_view.active_session_view_state.base_ready);
}

#[test]
fn open_project_session_restores_hot_view_without_prewarm() {
    let mut app = app();
    app.navigation_tabs.project_path = Some("/tmp/project".to_string());
    app.session_state.sessions = vec![session_info("a", 1, 1), session_info("b", 1, 1)];
    app.session_state.active_session_id = Some("a".to_string());
    app.chat_view.chat = vec![chat_message("session a")];
    app.chat_view.chat_message_ids = vec![Some("a-message".to_string())];
    app.chat_view.active_session_view_state.base_ready = true;
    app.chat_view.active_session_view_state.prepared_chat_ui_chunks.insert(0);
    app.chat_view.active_session_view_state.pinned_chat_ui_chunk_start = Some(0);
    app.chat_view.chat_render_cache.insert(0, crate::app::models::ChatRenderCacheEntry::default());
    app.chat_view.chat_virtualizer.sync_len(app.chat_view.chat.len(), 100.0);
    app.chat_view.chat_virtualizer.set_viewport_height(100.0);
    app.chat_view.chat_virtualizer.scroll_to_item_anchor(0, 0.0, 0.0);
    app.sync_chat_virtualizer_compat_fields();
    let a_scroll_id = app.chat_view.chat_scroll_id.clone();
    let a_window = app.chat_view.chat_virtualizer.window();

    let _ = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::OpenProjectSessionPressed(
            "/tmp/project".to_string(),
            "b".to_string(),
        ),
    );
    app.chat_view.chat = vec![chat_message("session b")];
    app.chat_view.active_session_view_state.base_ready = true;

    let task = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::OpenProjectSessionPressed(
            "/tmp/project".to_string(),
            "a".to_string(),
        ),
    );

    assert!(task.is_some());
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("a"));
    assert_eq!(app.chat_view.chat[0].content, "session a");
    assert_eq!(app.chat_view.chat_scroll_id, a_scroll_id);
    assert_eq!(app.chat_view.chat_virtualizer.window().visible_start_idx, a_window.visible_start_idx);
    assert_eq!(app.chat_view.chat_virtualizer.window().visible_end_idx, a_window.visible_end_idx);
    assert!(app.chat_view.active_session_view_state.base_ready);
    assert!(!app.chat_view.active_session_view_state.ui_preparing);
    assert!(app.chat_view.active_session_view_state.prepared_chat_ui_chunks.contains(&0));
    assert!(!app.chat_view.active_session_view_state.preparing_chat_ui_chunks.contains(&0));
    assert!(app.chat_view.chat_render_cache.contains_key(&0));
}

#[test]
fn reopening_before_history_arrives_can_load_fresh_history() {
    use crate::app::message::project::{PreparedSessionOpenSource, ProjectMessage};

    let mut app = app();
    let project_path = "/tmp/project";
    app.navigation_tabs.project_path = Some(project_path.into());
    app.session_state.sessions = vec![session_info("a", 0, 0), session_info("b", 0, 0)];
    let open = |app: &mut crate::app::App, id: &str| {
        super::handle(
            app,
            ProjectMessage::OpenProjectSessionPressed(project_path.into(), id.into()),
        )
        .expect("sidebar click should be handled")
    };
    let _ = open(&mut app, "a");
    let first_open = app.session_state.session_view_cache.open_generation();
    assert!(app.chat_view.active_session_view_state.ui_preparing);
    let _ = open(&mut app, "b");
    assert!(!app.session_state.session_view_cache.contains("a"));

    let loaded = |generation, content| {
        let mut history = ui_store_session("a", vec![Some("a-message".into())]);
        history.messages[0].content = content;
        ProjectMessage::SessionOpenPrepared {
            target_session_id: "a".into(),
            project_path: project_path.into(),
            open_generation: generation,
            source: PreparedSessionOpenSource::RemoteHistory,
            result: Ok(crate::app::session::prepare_session_open_from_ui_store(history, false)),
        }
    };
    let _ = open(&mut app, "a");
    let second_open = app.session_state.session_view_cache.open_generation();
    let _ = super::super::lifecycle::handle(&mut app, loaded(first_open, "old history".into()));
    assert!(app.chat_view.chat.is_empty());
    let _ = super::super::lifecycle::handle(&mut app, loaded(second_open, "current history".into()));
    assert_eq!(app.chat_view.chat[0].content, "current history");
    assert!(app.chat_view.active_session_view_state.base_ready);
    assert!(!app.chat_view.active_session_view_state.ui_preparing);
}

#[test]
fn hot_restore_preserves_virtual_window_and_scroll_anchor() {
    let mut app = app();
    app.navigation_tabs.project_path = Some("/tmp/project".to_string());
    app.session_state.sessions = vec![session_info("a", 1, 1), session_info("b", 1, 1)];
    app.session_state.active_session_id = Some("a".to_string());
    app.chat_view.chat = (0..80).map(|idx| chat_message(&format!("message {idx}"))).collect();
    app.chat_view.active_session_view_state.base_ready = true;
    app.chat_view.chat_virtualizer.sync_len(app.chat_view.chat.len(), 100.0);
    app.chat_view.chat_virtualizer.set_viewport_height(300.0);
    app.chat_view.chat_virtualizer.scroll_to_item_anchor(40, 0.0, 0.0);
    app.sync_chat_virtualizer_compat_fields();
    let expected_window = app.chat_view.chat_virtualizer.window();
    let expected_scroll_id = app.chat_view.chat_scroll_id.clone();
    let expected_offset = app.chat_view.chat_scroll_offset_y;

    let _ = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::OpenProjectSessionPressed(
            "/tmp/project".to_string(),
            "b".to_string(),
        ),
    );
    app.chat_view.chat = vec![chat_message("session b")];
    app.chat_view.active_session_view_state.base_ready = true;
    let _ = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::OpenProjectSessionPressed(
            "/tmp/project".to_string(),
            "a".to_string(),
        ),
    );

    let restored_window = app.chat_view.chat_virtualizer.window();
    assert_eq!(app.chat_view.chat_scroll_id, expected_scroll_id);
    assert_eq!(app.chat_view.chat_scroll_offset_y, expected_offset);
    assert_eq!(restored_window.visible_start_idx, expected_window.visible_start_idx);
    assert_eq!(restored_window.visible_end_idx, expected_window.visible_end_idx);
    assert_eq!(restored_window.render_start_idx, expected_window.render_start_idx);
    assert_eq!(restored_window.render_end_idx, expected_window.render_end_idx);
}

#[test]
fn cold_session_open_applies_cached_history_and_prepares_base_ui() {
    let mut app = app();
    app.session_state.active_session_id = Some("target".to_string());
    app.chat_view.chat_render_cache.insert(99, crate::app::models::ChatRenderCacheEntry::default());
    let prepared = crate::app::session::prepare_session_open_from_ui_store(
        ui_store_session("target", vec![Some("message-1".to_string())]),
        false,
    );

    let _ = super::super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "target".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::UiStore,
            result: Ok(prepared),
        },
    )
    .expect("prepared session should be handled");

    assert_eq!(app.chat_view.chat.len(), 1);
    assert_eq!(app.chat_view.chat[0].content, "loaded history");
    assert_eq!(app.chat_view.chat_message_ids, vec![Some("message-1".to_string())]);
    assert!(app.chat_view.active_session_view_state.base_ready);
    assert!(!app.chat_view.active_session_view_state.ui_preparing);
    assert!(app.chat_view.active_session_view_state.prepared_chat_ui_chunks.contains(&0));
    assert!(!app.chat_view.chat_render_cache.contains_key(&99));
}

#[test]
fn opening_media_only_history_keeps_the_conversation_model() {
    use crate::app::message::project::{PreparedSessionOpenSource, ProjectMessage};

    let mut app = app();
    app.session_state.active_session_id = Some("target".into());
    app.session_state.model = "provider/chat-model".into();
    app.prepare_historical_session_model("target");
    let mut history = ui_store_session("target", vec![Some("message-1".into())]);
    history.steps.push(crate::app::models::ChatSessionStep {
        index: 0,
        turn_id: None,
        started_ms: 1,
        finished_ms: Some(2),
        start_snapshot_path: None,
        finish_snapshot_path: None,
        usage: Default::default(),
        cost_usd: None,
        finish_reason: Some("media".into()),
        model: Some("provider/file-recognition-model".into()),
        tool_timings: Vec::new(),
    });
    let prepared = crate::app::session::prepare_session_open_from_ui_store(history, false);
    let _ = super::super::lifecycle::handle(
        &mut app,
        ProjectMessage::SessionOpenPrepared {
            target_session_id: "target".into(),
            project_path: "/tmp/project".into(),
            open_generation: 0,
            source: PreparedSessionOpenSource::UiStore,
            result: Ok(prepared),
        },
    )
    .expect("prepared session should be handled");

    assert_eq!(app.chat_view.chat.len(), 1);
    assert_eq!(app.chat_model_for_send(&app.current_session_runtime()).as_deref(), Some("provider/chat-model"));
}

#[test]
fn prepared_session_open_moves_messages_into_app() {
    let mut app = app();
    app.session_state.active_session_id = Some("target".to_string());
    let prepared = crate::app::session::prepare_session_open_from_ui_store(
        ui_store_session("target", vec![Some("message-1".to_string())]),
        false,
    );
    let messages_ptr = prepared.messages.as_ptr();

    let _ = super::super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "target".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::UiStore,
            result: Ok(prepared),
        },
    )
    .expect("prepared session should be handled");

    assert_eq!(app.chat_view.chat.as_ptr(), messages_ptr);
}

#[test]
fn equal_remote_refresh_keeps_hot_render_cache_and_scroll_id() {
    let mut app = app();
    app.session_state.active_session_id = Some("target".to_string());
    let ui_store = ui_store_session("target", vec![Some("message-1".to_string())]);
    let prepared = crate::app::session::prepare_session_open_from_ui_store(ui_store.clone(), false);
    let _ = super::super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "target".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::UiStore,
            result: Ok(prepared),
        },
    );
    let scroll_id = app.chat_view.chat_scroll_id.clone();
    let render_hash = app.chat_view.chat_render_cache.get(&0).map(|entry| entry.content_hash);
    let remote = crate::app::session::prepare_session_open_from_ui_store(ui_store, false);

    let task = super::super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "target".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::RemoteHistory,
            result: Ok(remote),
        },
    )
    .expect("equal remote result should be handled");

    assert_eq!(app.chat_view.chat_scroll_id, scroll_id);
    assert_eq!(app.chat_view.chat_render_cache.get(&0).map(|entry| entry.content_hash), render_hash);
    assert_eq!(task.units(), 0);
}

#[test]
fn empty_remote_refresh_finishes_session_loading() {
    let mut app = app();
    app.session_state.active_session_id = Some("target".to_string());
    app.chat_view.active_session_view_state.ui_preparing = true;
    let prepared = crate::app::session::prepare_session_open(
        "target".to_string(),
        Vec::new(),
        Vec::new(),
        crate::app::models::TokenUsage::default(),
        Vec::new(),
        Vec::new(),
        0,
        None,
        false,
    );

    let _ = super::super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "target".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::RemoteHistory,
            result: Ok(prepared),
        },
    );

    assert!(!app.chat_view.active_session_view_state.ui_preparing);
}

#[test]
fn short_remote_refresh_preserves_prepared_history() {
    let mut app = app();
    app.session_state.active_session_id = Some("target".to_string());
    let mut local = ui_store_session(
        "target",
        vec![
            Some("message-1".to_string()),
            Some("message-2".to_string()),
            Some("message-3".to_string()),
        ],
    );
    local.messages = vec![chat_message("first"), chat_message("second"), chat_message("third")];
    let _ = super::super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "target".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::UiStore,
            result: Ok(crate::app::session::prepare_session_open_from_ui_store(local, false)),
        },
    );

    let mut tail = ui_store_session("target", vec![Some("message-3".to_string())]);
    tail.messages = vec![chat_message("third")];
    let _ = super::super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "target".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::RemoteHistory,
            result: Ok(crate::app::session::prepare_session_open_from_ui_store(tail, false)),
        },
    );

    assert_eq!(
        app.chat_view.chat_message_ids,
        vec![
            Some("message-1".to_string()),
            Some("message-2".to_string()),
            Some("message-3".to_string()),
        ]
    );
    assert_eq!(
        app.chat_view.chat.iter().map(|message| message.content.as_str()).collect::<Vec<_>>(),
        vec!["first", "second", "third"]
    );

    let empty = crate::app::session::prepare_session_open(
        "target".to_string(),
        Vec::new(),
        Vec::new(),
        crate::app::models::TokenUsage::default(),
        Vec::new(),
        Vec::new(),
        0,
        None,
        false,
    );
    let _ = super::super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "target".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::RemoteHistory,
            result: Ok(empty),
        },
    );

    assert_eq!(
        app.chat_view.chat_message_ids,
        vec![
            Some("message-1".to_string()),
            Some("message-2".to_string()),
            Some("message-3".to_string()),
        ]
    );
}

#[test]
fn remote_refresh_does_not_restore_messages_after_explicit_reset() {
    let mut app = app();
    app.session_state.active_session_id = Some("target".to_string());
    app.chat_view.chat = vec![chat_message("retained")];
    app.chat_view.chat_message_ids = vec![Some("message-1".to_string())];
    app.mark_session_history_reset_boundary("target".to_string(), app.chat_view.chat_message_ids.clone());

    let mut stale = ui_store_session(
        "target",
        vec![Some("message-1".to_string()), Some("message-2".to_string())],
    );
    stale.messages = vec![chat_message("retained"), chat_message("removed")];
    let _ = super::super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "target".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::RemoteHistory,
            result: Ok(crate::app::session::prepare_session_open_from_ui_store(stale, false)),
        },
    );

    assert_eq!(app.chat_view.chat_message_ids, vec![Some("message-1".to_string())]);
    assert_eq!(
        app.chat_view.chat.iter().map(|message| message.content.as_str()).collect::<Vec<_>>(),
        vec!["retained"]
    );
}

#[test]
fn remote_history_error_finishes_session_loading() {
    let mut app = app();
    app.session_state.active_session_id = Some("target".to_string());
    app.chat_view.active_session_view_state.ui_preparing = true;

    let _ = super::super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "target".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::RemoteHistory,
            result: Err("gateway unavailable".to_string()),
        },
    );

    assert!(!app.chat_view.active_session_view_state.ui_preparing);
    assert_eq!(
        app.input_feedback.error_message.as_deref(),
        Some("Failed to load session messages: gateway unavailable")
    );
}

#[test]
fn changed_remote_refresh_replaces_snapshot_once() {
    let mut app = app();
    app.session_state.active_session_id = Some("target".to_string());
    let initial = ui_store_session("target", vec![Some("message-1".to_string())]);
    let _ = super::super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "target".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::UiStore,
            result: Ok(crate::app::session::prepare_session_open_from_ui_store(initial, false)),
        },
    );
    let initial_scroll_id = app.chat_view.chat_scroll_id.clone();

    let mut changed = ui_store_session("target", vec![Some("message-2".to_string())]);
    changed.messages[0].content = "remote replacement".to_string();
    let prepared = crate::app::session::prepare_session_open_from_ui_store(changed, false);
    let _ = super::super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "target".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::RemoteHistory,
            result: Ok(prepared.clone()),
        },
    );
    let replacement_scroll_id = app.chat_view.chat_scroll_id.clone();

    assert_ne!(replacement_scroll_id, initial_scroll_id);
    assert_eq!(app.chat_view.chat[0].content, "remote replacement");

    let _ = super::super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "target".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::RemoteHistory,
            result: Ok(prepared),
        },
    );

    assert_eq!(app.chat_view.chat_scroll_id, replacement_scroll_id);
    assert_eq!(app.chat_view.chat[0].content, "remote replacement");
}

#[test]
fn stale_async_result_cannot_overwrite_new_active_session() {
    let mut app = app();
    app.session_state.active_session_id = Some("a".to_string());
    let stale_open_generation = app.session_state.session_view_cache.begin_open("a");
    app.session_state.active_session_id = Some("b".to_string());
    let current_open_generation = app.session_state.session_view_cache.begin_open("b");
    app.chat_view.chat = vec![chat_message("session b")];

    let stale = crate::app::session::prepare_session_open_from_ui_store(
        ui_store_session("a", vec![Some("a-message".to_string())]),
        false,
    );
    let _ = super::super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "a".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: stale_open_generation,
            source: crate::app::message::project::PreparedSessionOpenSource::RemoteHistory,
            result: Ok(stale),
        },
    );

    assert_eq!(app.session_state.active_session_id.as_deref(), Some("b"));
    assert_eq!(app.chat_view.chat[0].content, "session b");
    assert!(app.session_state.session_view_cache.is_current_open("b", current_open_generation));
}

#[test]
fn open_project_session_uses_global_model_until_its_history_is_restored() {
    let mut app = app();
    let mut target = session_info("target", 1, 1);
    target.directory = "/tmp/known-project".to_string();
    app.session_state.sessions = vec![target];
    app.navigation_tabs.project_path = Some("/tmp/known-project".to_string());
    app.session_state.active_session_id = Some("previous".to_string());
    app.session_state.model = "provider/previous-model".to_string();
    app.get_session_runtime_mut("previous").model = "provider/previous-model".to_string();

    let task = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::OpenProjectSessionPressed(
            "/tmp/known-project".to_string(),
            "target".to_string(),
        ),
    );

    assert!(task.is_some());
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("target"));
    assert_eq!(app.session_state.model, "provider/previous-model");

    let runtime = app.session_state.session_runtime_states.get("target").expect("target runtime");
    assert_eq!(runtime.model, "provider/previous-model");

    assert!(runtime.restore_model_from_history);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn digital_employees_sidebar_opens_cached_chat_in_another_project_immediately() {
    use crate::app::config::desktop_test_gateway::temp_home;
    use crate::app::digital_employees::Event;
    use crate::app::message::ProjectMessage;
    use crate::app::{Message, Screen};

    let (_lock, home, _environment) = temp_home();
    let mut app = app();
    let project = home.path().join("chat").to_string_lossy().into_owned();
    let mut target = session_info("cached-chat", 0, 0);
    target.directory = project.clone();
    let id = target.id.clone();
    app.workspace_state.recent_projects.push(project.clone());
    app.workspace_state.project_sessions.insert(project.clone(), vec![target]);
    app.navigation_tabs.project_path = Some(home.path().join("other").to_string_lossy().into_owned());

    let _ = app.update(Message::DigitalEmployees(Box::new(Event::Open)));
    assert_eq!(app.navigation_tabs.screen, Screen::DigitalEmployees);

    let _ = app.update(Message::Project(Box::new(ProjectMessage::OpenProjectSessionPressed(
        project.clone(),
        id.clone(),
    ))));

    let (project_tab, _) = desktop_workspace::projects::project_tab(&project);
    assert_eq!(app.navigation_tabs.screen, Screen::Project);
    assert_eq!(app.navigation_tabs.active_tab_id.as_deref(), Some(project_tab.as_str()));
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(project.as_str()));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some(id.as_str()));
}

#[test]
fn child_session_navigation_project_route_checks_persisted_source() {
    use crate::app::message::project::ProjectMessage;

    for (source, opens) in [
        ("agent-tool:run", false),
        ("plan-run:run", false),
        ("ordinary-fork", true),
        ("visible-task:run", true),
    ] {
        let mut app = app();
        let path = "/tmp/known-project";
        app.navigation_tabs.project_path = Some(path.into());
        app.session_state.input_popovers.recommended_prompt = true;
        app.session_state.active_session_id = Some("parent".into());
        let mut target = session_info("target", 0, 0);
        target.parent_id = Some("nested-parent".into());
        target.directory = path.into();
        target.slug = source.into();
        app.session_state.sessions = vec![target];
        app.get_session_runtime_mut("target").workflow_mode_enabled = true;

        let _ = super::handle(
            &mut app,
            ProjectMessage::OpenProjectSessionPressed(path.into(), "target".into()),
        );
        assert_eq!(
            app.session_state.active_session_id.as_deref(),
            Some(if opens { "target" } else { "parent" }),
            "{source}"
        );
        assert_eq!(app.session_state.input_popovers.recommended_prompt, !opens);
        assert!(app.get_session_runtime("target").workflow_mode_enabled);
    }
}

#[test]
fn child_session_navigation_missing_metadata_keeps_the_current_session() {
    use crate::app::message::project::ProjectMessage;

    let mut app = app();
    app.navigation_tabs.project_path = Some("/tmp/known-project".into());
    app.session_state.active_session_id = Some("parent".into());
    app.chat_view.chat = vec![chat_message("父会话内容")];

    let _ = super::handle(
        &mut app,
        ProjectMessage::OpenProjectSessionPressed(
            "/tmp/known-project".into(),
            "uncached-child".into(),
        ),
    );
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("parent"));
    assert_eq!(app.chat_view.chat[0].content, "父会话内容");
}

#[test]
fn child_session_navigation_resolution_rejects_internal_and_stale_results() {
    use crate::app::message::project::ProjectMessage;

    let mut app = app();
    let path = "/tmp/known-project";
    app.navigation_tabs.project_path = Some(path.into());
    app.session_state.active_session_id = Some("parent".into());
    let _ = super::handle(
        &mut app,
        ProjectMessage::OpenProjectSessionPressed(path.into(), "uncached".into()),
    );
    let generation = app.session_state.session_view_cache.navigation_generation;
    let mut info = session_info("uncached", 0, 0);
    info.directory = path.into();
    info.mark_agent_tool();
    let reply = |info, generation| ProjectMessage::SessionNavigationResolved {
        generation,
        from_project: Some(path.into()),
        from_session: Some("parent".into()),
        result: Ok((path.into(), Box::new(info))),
    };

    let _ = super::handle(&mut app, reply(info.clone(), generation));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("parent"));

    info.slug = "visible-task:run".into();
    let _ = super::handle(&mut app, reply(info.clone(), generation - 1));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("parent"));

    app.navigation_tabs.project_path = Some("/tmp/other-project".into());
    let _ = super::handle(&mut app, reply(info.clone(), generation));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("parent"));

    app.navigation_tabs.project_path = Some(path.into());
    let _ = super::handle(&mut app, reply(info, generation));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("uncached"));
}

#[test]
fn current_session_navigation_failure_is_visible_and_stale_failure_is_ignored() {
    use crate::app::message::project::ProjectMessage;

    let mut app = app();
    let generation = 2;
    app.session_state.session_view_cache.navigation_generation = generation;
    let failure = |generation| ProjectMessage::SessionNavigationResolved {
        generation,
        from_project: None,
        from_session: None,
        result: Err("project unavailable".into()),
    };
    app.navigation_tabs.project_path = None;
    let _ = super::handle(&mut app, failure(generation - 1));
    assert!(app.toast_state.active_toast.is_none());
    let _ = super::handle(&mut app, failure(generation));
    assert!(app.toast_state.active_toast.as_ref().unwrap().message.contains("project unavailable"));
    assert!(app.session_state.active_session_id.is_none());
}

#[test]
fn open_project_session_keeps_workflow_mode_for_root_session() {
    let mut app = app();
    let mut root = session_info("root", 0, 0);
    root.directory = "/tmp/known-project".to_string();
    app.session_state.sessions = vec![root];
    app.navigation_tabs.project_path = Some("/tmp/known-project".to_string());
    app.get_session_runtime_mut("root").workflow_mode_enabled = true;
    app.get_session_runtime_mut("root").goal_mode_enabled = true;

    let task = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::OpenProjectSessionPressed(
            "/tmp/known-project".to_string(),
            "root".to_string(),
        ),
    );

    assert!(task.is_some());
    assert!(app.get_session_runtime("root").workflow_mode_enabled);
    assert!(app.get_session_runtime("root").goal_mode_enabled);
}













#[test]
fn project_create_session_opens_picker_when_worktree_enabled() {
    let mut app = app();
    let path = "/tmp/project".to_string();
    app.navigation_tabs.project_path = Some("/tmp/other-project".to_string());
    app.workspace_state.project_worktree_enabled.insert(path.clone(), true);
    app.workspace_state.new_session_picker_options.push(("old".to_string(), "旧".to_string()));
    app.workspace_state.new_session_worktree_name = "old-name".to_string();
    app.workspace_state.new_session_delete_error = Some("old error".to_string());

    let task = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::ProjectCreateSession(path.clone()),
    );

    assert!(task.is_some());
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(path.as_str()));
    assert_eq!(app.workspace_state.new_session_picker_project, Some(path));
    assert!(app.workspace_state.new_session_picker_options.is_empty());
    assert!(app.workspace_state.new_session_worktree_name.is_empty());
    assert!(app.workspace_state.new_session_delete_error.is_none());
}

#[test]
fn desktop_first_response_project_create_session_opens_a_blank_draft() {
    let mut app = app();
    let path = "/tmp/project".to_string();
    app.navigation_tabs.project_path = Some("/tmp/other-project".to_string());
    app.workspace_state.project_worktree_enabled.insert(path.clone(), false);
    app.workspace_state.new_session_picker_project = Some(path.clone());
    app.workspace_state.new_session_picker_options = vec![(path.clone(), "Main".to_string())];
    app.workspace_state.new_session_worktree_name = "stale-name".to_string();
    app.workspace_state.new_session_reset_error = Some("stale error".to_string());

    let task = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::ProjectCreateSession(path.clone()),
    );

    assert!(task.is_some());
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(path.as_str()));
    assert!(app.workspace_state.new_session_picker_project.is_none());
    assert!(app.workspace_state.new_session_picker_options.is_empty());
    assert!(app.workspace_state.new_session_worktree_name.is_empty());
    assert!(app.workspace_state.new_session_reset_error.is_none());
    assert!(!app.workspace_state.new_session_creating);
    assert!(app.session_state.active_session_id.is_none());
    assert!(app.session_state.sessions.is_empty());
    assert!(app.chat_view.chat.is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn opening_a_chat_or_creating_a_draft_restores_its_project_terminal() {
    use crate::app::config::desktop_test_gateway::temp_home;
    use crate::app::message::project::ProjectMessage;

    let (_lock, home, _environment) = temp_home();
    let project = home.path().join("chat").to_string_lossy().into_owned();
    let mut app = app();
    let _ = app.open_project(project.clone());

    for create_draft in [false, true] {
        let other = home.path().join(format!("terminal-{create_draft}"));
        assert!(app.select_terminal_project(other.to_string_lossy().into_owned()));
        app.terminal.set_visible(true);

        if create_draft {
            let _ = super::handle(&mut app, ProjectMessage::ProjectCreateSession(project.clone()));
            assert!(app.session_state.active_session_id.is_none());
        } else {
            let _ = super::open_project_session(
                &mut app,
                project.clone(),
                "existing-chat".into(),
                None,
                None,
            );
            assert_eq!(app.session_state.active_session_id.as_deref(), Some("existing-chat"));
        }
        assert_eq!(app.terminal_project_path(), Some(project.as_str()));
        assert!(!app.terminal.is_visible);
        assert!(app.terminal.tabs.is_empty());
    }
}

#[test]
fn project_create_session_ignores_duplicate_request_while_creation_is_running() {
    let mut app = app();
    app.navigation_tabs.project_path = Some("/tmp/current".to_string());
    app.workspace_state.new_session_creating = true;

    let task = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::ProjectCreateSession(
            "/tmp/duplicate".to_string(),
        ),
    );

    assert!(task.is_some());
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some("/tmp/current"));
    assert!(app.workspace_state.new_session_creating);
}

#[test]
fn session_create_failure_clears_progress_and_shows_error() {
    let mut app = app();
    app.workspace_state.new_session_creating = true;

    let task = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionCreateFailed(
            "gateway unavailable".to_string(),
        ),
    );

    assert!(task.is_some());
    assert!(!app.workspace_state.new_session_creating);
    assert!(
        app.toast_state.active_toast.as_ref().is_some_and(|toast| toast.message.contains("创建新会话失败"))
    );
}

#[test]
fn project_info_loaded_ignores_error_and_stale_project_result() {
    let mut app = app();
    app.navigation_tabs.project_path = Some("/tmp/current".to_string());
    app.workspace_state.project_id = Some("original-id".to_string());
    app.git.selected_branch = Some("original-branch".to_string());
    app.workspace_state.project_updated_at_ms = Some(7);

    let _ = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::ProjectInfoLoaded(Err(
            "not available".to_string()
        )),
    );
    let _ =
        super::handle(
            &mut app,
            crate::app::message::project::ProjectMessage::ProjectInfoLoaded(Ok(
                loaded_project_info("/tmp/stale", 99, Some("stale-branch")),
            )),
        );

    assert_eq!(app.workspace_state.project_id.as_deref(), Some("original-id"));
    assert_eq!(app.git.selected_branch.as_deref(), Some("original-branch"));
    assert_eq!(app.workspace_state.project_updated_at_ms, Some(7));
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn local_project_time_only_fills_missing_data_for_the_current_git_project() {
    let mut app = app();
    let loaded =
        |path: &str, modified_ms| crate::app::message::ProjectMessage::ProjectModifiedTimeLoaded {
            project_path: path.into(),
            modified_ms,
        };
    app.navigation_tabs.project_path = Some("/current".into());
    app.workspace_state.project_is_git_repo = true;
    let _ = super::handle(&mut app, loaded("/old", 123));
    assert_eq!(app.workspace_state.project_updated_at_ms, None);
    let _ = super::handle(&mut app, loaded("/current", 234));
    assert_eq!(app.workspace_state.project_updated_at_ms, Some(234));
    app.workspace_state.project_updated_at_ms = Some(456);
    let _ = super::handle(&mut app, loaded("/current", 345));
    assert_eq!(app.workspace_state.project_updated_at_ms, Some(456));
}

#[test]
fn project_info_loaded_applies_current_project_identity_timestamp_and_branch() {
    let mut app = app();
    app.navigation_tabs.project_path = Some("/tmp/current".to_string());

    let _ =
        super::handle(
            &mut app,
            crate::app::message::project::ProjectMessage::ProjectInfoLoaded(Ok(
                loaded_project_info("/tmp/current", 42, Some("main")),
            )),
        );

    assert_eq!(app.workspace_state.project_id.as_deref(), Some("project-id"));
    assert_eq!(app.workspace_state.project_updated_at_ms, Some(42));
    assert_eq!(app.git.selected_branch.as_deref(), Some("main"));
    assert!(app.workspace_state.project_is_git_repo);
}

#[test]
fn project_info_loaded_preserves_logical_pool_when_vcs_absent() {
    let mut app = app();
    app.navigation_tabs.project_path = Some("/tmp/current".to_string());
    app.workspace_state.project_is_git_repo = true;
    app.task_board.task_board_worktree_snapshot_loading = true;
    app.task_board.task_board_last_worktree_snapshot_at_ms = 99;
    app.task_board.task_board_worktree_snapshot = Some(crate::app::task::WorktreePoolSnapshot {
        repo_root: String::new(),
        pool_root: String::new(),
        base_branch: String::new(),
        idle_count: 1,
        busy_count: 0,
        tainted_count: 0,
        recycling_count: 0,
        dead_count: 0,
        merge_target_locks: Vec::new(),
        slots: Vec::new(),
    });
    let mut loaded = loaded_project_info("/tmp/current", 42, Some("main"));
    loaded.info.vcs = None;

    let _ = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::ProjectInfoLoaded(Ok(loaded)),
    );

    assert!(!app.workspace_state.project_is_git_repo);
    let snapshot = app.task_board.task_board_worktree_snapshot.as_ref().unwrap();
    assert_eq!(snapshot.idle_count, 1);
    assert!(app.task_board.task_board_worktree_snapshot_loading);
    assert_eq!(app.task_board.task_board_last_worktree_snapshot_at_ms, 99);
}

#[test]
fn project_info_loaded_maps_zero_timestamp_to_none_and_keeps_branch_when_missing() {
    let mut app = app();
    app.navigation_tabs.project_path = Some("/tmp/current".to_string());
    app.git.selected_branch = Some("existing".to_string());
    app.workspace_state.project_updated_at_ms = Some(42);

    let _ =
        super::handle(
            &mut app,
            crate::app::message::project::ProjectMessage::ProjectInfoLoaded(Ok(
                loaded_project_info("/tmp/current", 0, None),
            )),
        );

    assert_eq!(app.workspace_state.project_updated_at_ms, None);
    assert_eq!(app.git.selected_branch.as_deref(), Some("existing"));
}

#[test]
fn project_info_loaded_updates_recent_project_icon_color_and_start_command() {
    let mut app = app();
    app.navigation_tabs.project_path = Some("/tmp/current".to_string());
    app.workspace_state.recent_projects_meta = vec![recent_project_meta("/tmp/current", true, 60)];
    let mut loaded = loaded_project_info("/tmp/current", 11, Some("main"));
    loaded.info.icon = Some(project_types::Icon {
        url: None,
        override_icon: Some("rocket".to_string()),
        color: Some("#112233".to_string()),
    });
    loaded.info.commands =
        Some(project_types::Commands { start: Some("cargo run".to_string()) });

    let _ = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::ProjectInfoLoaded(Ok(loaded)),
    );

    let meta = &app.workspace_state.recent_projects_meta[0];
    assert_eq!(meta.icon.as_deref(), Some("rocket"));
    assert_eq!(meta.icon_color.as_deref(), Some("#112233"));
    assert_eq!(meta.worktree_start_command.as_deref(), Some("cargo run"));
    assert_eq!(app.workspace_state.project_id.as_deref(), Some("project-id"));
}

#[test]
fn project_branches_loaded_ignores_stale_project_and_applies_current_project() {
    let mut app = app();
    app.navigation_tabs.project_path = Some("/tmp/current".to_string());
    app.git.selected_branch = Some("main".to_string());

    let _ = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::ProjectBranchesLoaded {
            project_path: "/tmp/other".to_string(),
            selected_branch: Some("feature".to_string()),
            branches: vec!["feature".to_string()],
        },
    );
    assert_eq!(app.git.selected_branch.as_deref(), Some("main"));

    let _ = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::ProjectBranchesLoaded {
            project_path: "/tmp/current".to_string(),
            selected_branch: Some("develop".to_string()),
            branches: vec!["main".to_string(), "develop".to_string()],
        },
    );

    assert_eq!(app.git.selected_branch.as_deref(), Some("develop"));
    assert_eq!(app.git.branches, vec!["main".to_string(), "develop".to_string()]);
}



#[test]
fn handle_returns_none_for_message_owned_by_another_project_submodule() {
    let mut app = app();

    let task = super::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::ProjectToolsMenuClosed,
    );

    assert!(task.is_none());
}

#[test]
fn bounded_session_open_and_prepend_keep_message_times_and_save_sequence_base() {
    use crate::app::i18n::chat::MessageMeta;
    use crate::app::message::project::{PreparedSessionOpenSource, ProjectMessage};
    use session_ui_types::{ChatRole, ProcessingTiming, SessionMessageRecord};
    let mut app = app();
    app.session_state.active_session_id = Some("paged".into());
    let generation = app.session_state.session_view_cache.begin_open("paged");
    let record = |seq_no| {
        let mut message = chat_message("loaded history");
        if seq_no == 100 {
            message.role = ChatRole::Assistant;
            message.model = Some("provider/model".into());
            message.processing_timing = Some(ProcessingTiming {
                started_ms: 1_000,
                completed_ms: Some(2_000),
                processing_elapsed_ms: Some(1_000),
                llm_elapsed_ms: None,
            });
        }
        SessionMessageRecord { seq_no, message_id: Some(format!("message-{seq_no}")), message }
    };
    let reply_meta =
        Some(MessageMeta::Model { model: "provider/model".into(), time_ms: Some(2_000) });
    let prepared = crate::app::session::prepare_bounded_session_open(
        vw_api_session::GatewaySessionUiSummary {
            agent_binding: None,
            full_access: None,
            id: "paged".into(),
            title: "Session".into(),
            updated_ms: 42,
            message_count: 102,
            call_count: 0,
            last_content: None,
        },
        vw_api_session::GatewaySessionMessagePage {
            items: vec![record(100), record(101)],
            next_cursor: Some("older".into()),
            previous_cursor: None,
            total_count: 102,
        },
        false,
    );
    let _ = super::super::lifecycle::handle(
        &mut app,
        ProjectMessage::SessionOpenPrepared {
            target_session_id: "paged".into(),
            project_path: "/repo".into(),
            open_generation: generation,
            source: PreparedSessionOpenSource::RemoteHistory,
            result: Ok(prepared),
        },
    );
    assert_eq!(app.session_state.session_runtime_states["paged"].stream_save.seq_base, 100);
    assert_eq!(
        app.chat_view.active_session_view_state.message_meta_texts,
        vec![reply_meta.clone(), None],
    );
    assert!(app.session_state.paged_chat_timeline.as_mut().unwrap().begin_prepend("older"));
    let page = crate::app::session::prepare_timeline_page(
        "paged",
        vw_api_session::GatewaySessionMessagePage {
            items: vec![record(98), record(99)],
            next_cursor: Some("older-again".into()),
            previous_cursor: None,
            total_count: 102,
        },
    );
    let _ = super::super::lifecycle::handle(
        &mut app,
        ProjectMessage::SessionHistoryPageLoaded {
            session_id: "paged".into(),
            open_generation: generation,
            requested_cursor: "older".into(),
            result: Ok(page),
        },
    );
    assert_eq!(app.chat_view.chat.len(), 4);
    assert_eq!(app.session_state.session_runtime_states["paged"].stream_save.seq_base, 98);
    let paged_meta = vec![None, Some(MessageMeta::Time(1_000)), reply_meta, None];
    assert_eq!(app.chat_view.active_session_view_state.message_meta_texts, paged_meta);

    app.navigation_tabs.project_path = Some("/repo".into());
    assert!(app.session_state.paged_chat_timeline.as_mut().unwrap().begin_prepend("older-again"));
    let _ = super::open_project_session(&mut app, "/repo".into(), "other".into(), None, None);
    assert!(app.session_state.paged_chat_timeline.is_none());
    let _ = super::open_project_session(&mut app, "/repo".into(), "paged".into(), None, None);
    assert_eq!(app.chat_view.active_session_view_state.message_meta_texts, paged_meta);
    let reopened = app.session_state.session_view_cache.open_generation();
    let timeline = app.session_state.paged_chat_timeline.as_mut().unwrap();
    assert_ne!(generation, reopened);
    assert_eq!(timeline.generation(), reopened);
    assert!(timeline.begin_prepend("older-again"));

    let _ = super::super::lifecycle::handle(
        &mut app,
        ProjectMessage::SessionHistoryPageLoaded {
            session_id: "paged".into(),
            open_generation: generation,
            requested_cursor: "older-again".into(),
            result: Err("stale failure".into()),
        },
    );
    assert_eq!(
        app.session_state.paged_chat_timeline.as_ref().unwrap().in_flight_before(),
        Some("older-again"),
    );
}

#[test]
fn fork_selection_reopen_projects_authoritative_state_for_both_directories() {
    for directory in ["/repo", "/repo-worktree"] {
        for started in [false, true] {
            let mut app = app();
            app.navigation_tabs.project_path = Some("/repo".into());
            let mut info = session_info("fork", 0, 0);
            info.directory = directory.into();
            info.fork_execution_started = Some(started);
            let _ = super::open_project_session(
                &mut app,
                "/repo".into(),
                "fork".into(),
                Some(info),
                None,
            );
            assert_eq!(app.current_session_has_started(), started);
            assert_eq!(app.known_session_directory("fork").as_deref(), Some(directory));
        }
    }
}

#[test]
fn fork_selection_reopen_late_inherited_binding_keeps_explicit_native_selection() {
    let mut app = app();
    app.session_state.last_llm_full_access = Some(false);
    app.session_state.active_session_id = Some("fork".into());
    app.current_session_runtime_mut().fork_execution_started = Some(false);
    let _ = crate::app::message::chat::update(
        &mut app,
        crate::app::message::ChatMessage::SessionAgentSelected(None),
    );
    let mut prepared = crate::app::session::prepare_session_open_from_ui_store(
        ui_store_session("fork", vec![Some("inherited".into())]),
        false,
    );
    prepared.full_access = Some(true);
    prepared.agent_binding = Some(vw_api_chat_identity::SessionAgentIdentity {
        agent: "acp-claude".into(),
        acp_agent: Some("claude".into()),
        label: Some("Inherited Claude".into()),
    });
    let _ = super::super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "fork".into(),
            project_path: "/repo".into(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::UiStore,
            result: Ok(prepared),
        },
    );
    assert_eq!(app.current_session_runtime().acp_agent, None);
    assert_eq!(app.current_session_runtime().agent, None);
    assert!(!app.current_session_full_access());
}

#[test]
fn fork_selection_reopen_new_drafts_do_not_inherit_fork_authority() {
    let mut app = app();
    app.navigation_tabs.project_path = Some("/repo".into());
    app.session_state.active_session_id = Some("fork".into());
    app.current_session_runtime_mut().fork_execution_started = Some(false);
    app.current_session_runtime_mut().fork_request_submitted = true;
    app.current_session_runtime_mut().fork_agent_selected = true;
    let _ = app.switch_work_space_preserving_chat("/other".into());
    assert_eq!(app.current_session_runtime().fork_execution_started, None);
    assert!(!app.current_session_runtime().fork_request_submitted);
    assert!(!app.current_session_runtime().fork_agent_selected);
    let _ = super::open_session_draft(&mut app, "/repo".into(), "/repo".into());
    assert_eq!(app.current_session_runtime().fork_execution_started, None);
    assert!(!app.current_session_has_started());
}

#[test]
fn fork_selection_reopen_hot_cache_uses_fresh_authority() {
    let mut app = app();
    app.navigation_tabs.project_path = Some("/repo".into());
    let mut info = session_info("fork", 0, 0);
    info.directory = "/repo".into();
    info.fork_execution_started = Some(false);
    let _ = super::open_project_session(
        &mut app,
        "/repo".into(),
        "fork".into(),
        Some(info.clone()),
        None,
    );
    app.chat_view.chat = vec![chat_message("继承历史")];
    app.chat_view.chat_message_ids = vec![Some("inherited".into())];
    app.chat_view.active_session_view_state.ui_preparing = false;
    app.chat_view.active_session_view_state.base_ready = true;
    app.current_session_runtime_mut().fork_request_submitted = true;
    let _ = super::open_project_session(
        &mut app,
        "/repo".into(),
        "fork".into(),
        Some(info.clone()),
        None,
    );
    assert_eq!(app.chat_view.chat[0].content, "继承历史");
    assert!(!app.current_session_has_started());
    info.fork_execution_started = Some(true);
    let _ = super::open_project_session(&mut app, "/repo".into(), "fork".into(), Some(info), None);
    assert_eq!(app.chat_view.chat[0].content, "继承历史");
    assert!(app.current_session_has_started());
}

#[test]
fn mobile_session_selection_restores_cached_history_through_desktop_entry() {
    use crate::app::message::ViewMessage;
    let mut app = app();
    let mut target = session_info("mobile-history", 1, 1);
    target.directory = "/tmp/known-project".into();
    app.navigation_tabs.project_path = Some(target.directory.clone());
    app.workspace_state.project_sessions.insert(target.directory.clone(), vec![target.clone()]);
    app.session_state.sessions = vec![target.clone()];
    app.session_state.active_session_id = Some("previous".into());
    app.chat_view.chat = vec![chat_message("previous chat")];
    app.mobile_layout.drawer_open = true;
    app.mobile_layout.mine_open = true;
    app.navigation_tabs.screen = crate::app::Screen::Preview;
    app.navigation_panels.show_system_settings = true;
    app.get_session_runtime_mut(&target.id).request_lifecycle.is_requesting = true;
    app.store_session_chat_snapshot(
        target.id.clone(),
        crate::app::session::shared_chat_messages(vec![chat_message("历史会话正文")]),
        vec![Some("history-message".into())],
    );
    let _ = app.update(crate::app::Message::View(Box::new(ViewMessage::MobileSessionSelected(target.directory, target.id.clone()))));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some(target.id.as_str()));
    assert_eq!(app.chat_view.chat.len(), 1);
    assert_eq!(app.chat_view.chat[0].content, "历史会话正文");
    assert_eq!(app.chat_view.chat_message_ids, vec![Some("history-message".into())]);
    assert_eq!(app.navigation_tabs.screen, crate::app::Screen::Project);
    assert!(!app.mobile_layout.mine_open);
    assert!(!app.mobile_layout.drawer_open);
    assert!(!app.navigation_panels.show_system_settings);
}
