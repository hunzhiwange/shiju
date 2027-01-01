use crate::app::message::ViewMessage;
use crate::app::state::window_state::MainWindowState;
use crate::app::{App, Message, Screen};

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn terminal_sessions_and_project_links_follow_their_window() {
    let (mut app, _) = App::new();
    let a = iced::window::Id::unique();
    let b = iced::window::Id::unique();
    app.register_primary_window(a);
    app.navigation_tabs.project_path = Some("/alpha".into());
    app.terminal_project_override = Some("/linked".into());
    app.workbench_projects.linked_directory = Some("/linked".into());
    app.terminal.height = 321.0;
    let instance = app.terminal.panes.instance.clone();
    let parked = MainWindowState::for_new_window(&app).terminal;
    app.terminals_by_project.insert("/beta".into(), parked);
    let mut other = MainWindowState::for_new_window(&app);
    other.navigation_tabs.project_path = Some("/beta".into());
    app.insert_secondary_window(b, other);

    app.with_window_context(b, |app| {
        assert_eq!(app.terminal_project_path(), Some("/beta"));
        assert_ne!(app.terminal.panes.instance, instance);
        assert!(app.workbench_projects.linked_directory.is_none());
        assert!(app.terminals_by_project.is_empty());
        app.terminal.height = 456.0;
    }).unwrap();
    assert_eq!(app.main_window_id, Some(a));
    assert_eq!(app.terminal.height, 321.0);
    assert!(app.swap_in_window(b));
    assert_eq!(app.terminal.height, 456.0);
    app.navigation_tabs.project_path = None;
    assert!(app.remove_main_window(b));
    assert_eq!(app.main_window_id, Some(a));
    assert_eq!(app.terminal_project_path(), Some("/linked"));
    assert_eq!(app.workbench_projects.linked_directory.as_deref(), Some("/linked"));
    assert_eq!(app.terminal.panes.instance, instance);
    assert!(app.terminals_by_project.contains_key("/beta"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn terminal_actions_target_only_the_originating_live_window() {
    use crate::app::message::TerminalMessage;

    let (mut app, _) = App::new();
    let a = iced::window::Id::unique();
    let b = iced::window::Id::unique();
    app.register_primary_window(a);
    app.terminal_projects_collapsed = false;
    app.insert_secondary_window(b, MainWindowState::for_new_window(&app));
    let toggle = || crate::app::impls::wrap_for_window(b, Message::Terminal(Box::new(TerminalMessage::ToggleProjects)));
    let _ = app.update(toggle());
    assert_eq!(app.main_window_id, Some(a));
    assert!(!app.terminal_projects_collapsed);
    assert_eq!(app.with_window_context(b, |app| app.terminal_projects_collapsed), Some(true));
    assert!(app.remove_main_window(b));
    let _ = app.update(toggle());
    assert!(!app.terminal_projects_collapsed);
}

#[test]
fn switching_window_context_isolates_per_window_state() {
    let (mut app, _) = App::new();
    let win_a = iced::window::Id::unique();
    let win_b = iced::window::Id::unique();

    app.register_primary_window(win_a);
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/workspace/alpha".to_string());
    app.workspace_state.project_id = Some("alpha".to_string());
    app.workspace_state.project_is_git_repo = true;
    app.workspace_state.project_updated_at_ms = Some(42);
    app.session_state.active_session_id = Some("sess-a".to_string());

    let mut state_b = MainWindowState::new_default();
    state_b.navigation_tabs.screen = Screen::TaskBoard;
    state_b.navigation_tabs.project_path = Some("/workspace/beta".to_string());
    state_b.active_session_id = Some("sess-b".to_string());
    app.insert_secondary_window(win_b, state_b);

    let snap_a = app.window_snapshot(win_a).expect("window A snapshot");
    let snap_b = app.window_snapshot(win_b).expect("window B snapshot");
    assert_eq!(snap_a.screen, Screen::Project);
    assert_eq!(snap_a.project_path, Some("/workspace/alpha"));
    assert_eq!(snap_a.active_session_id, Some("sess-a"));
    assert_eq!(snap_b.screen, Screen::TaskBoard);
    assert_eq!(snap_b.project_path, Some("/workspace/beta"));
    assert_eq!(snap_b.active_session_id, Some("sess-b"));

    assert!(app.swap_in_window(win_b));
    assert_eq!(app.main_window_id, Some(win_b));
    assert_eq!(app.navigation_tabs.screen, Screen::TaskBoard);
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some("/workspace/beta"));
    assert!(app.workspace_state.project_id.is_none());
    assert!(!app.workspace_state.project_is_git_repo);
    assert!(app.workspace_state.project_updated_at_ms.is_none());
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("sess-b"));

    assert!(app.swap_in_window(win_a));
    assert_eq!(app.main_window_id, Some(win_a));
    assert_eq!(app.navigation_tabs.screen, Screen::Project);
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some("/workspace/alpha"));
    assert_eq!(app.workspace_state.project_id.as_deref(), Some("alpha"));
    assert!(app.workspace_state.project_is_git_repo);
    assert_eq!(app.workspace_state.project_updated_at_ms, Some(42));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("sess-a"));
}

#[test]
fn for_window_message_routes_and_drops_closed_window_events() {
    let (mut app, _) = App::new();
    let win_a = iced::window::Id::unique();
    let win_b = iced::window::Id::unique();
    let closed_win = iced::window::Id::unique();

    app.register_primary_window(win_a);
    app.insert_secondary_window(win_b, MainWindowState::new_default());

    let _ = app.update(Message::ForWindow(
        win_b,
        Box::new(Message::View(Box::new(ViewMessage::WindowMoved(win_b, 320.0, 240.0)))),
    ));

    assert_eq!(app.main_windows.active_id(), Some(win_a));
    assert_eq!(app.window_position, (0.0, 0.0));
    assert_eq!(app.window_snapshot(win_b).expect("window B").window_position, (320.0, 240.0));

    let _ = app.update(Message::ForWindow(
        closed_win,
        Box::new(Message::View(Box::new(ViewMessage::WindowMoved(closed_win, 999.0, 999.0)))),
    ));
    assert_eq!(app.window_position, (0.0, 0.0));
    assert_eq!(app.window_snapshot(win_b).expect("window B").window_position, (320.0, 240.0));
}

#[test]
fn per_window_model_agent_rename_and_git_view_state_are_isolated() {
    use vw_api_chat_identity::ReasoningEffortDto;

    let (mut app, _) = App::new();
    let win_a = iced::window::Id::unique();
    let win_b = iced::window::Id::unique();

    app.register_primary_window(win_a);
    app.navigation_tabs.project_path = Some("/workspace/alpha".to_string());
    app.navigation_sidebar.work_sidebar_collapsed = true;
    app.layout_drag.file_manager_width = 320.0;
    app.session_state.model = "openai/gpt-5".to_string();
    app.session_state.reasoning_effort = Some(ReasoningEffortDto::High);
    app.session_state.acp_agent = Some("codex".to_string());
    app.session_state
        .parked_project_tab_sessions
        .insert("/workspace/alpha".to_string(), "sess-parked-a".to_string());
    app.session_state.session_rename_id = Some("sess-a".to_string());
    app.session_state.session_rename_value = "重命名 A".to_string();
    app.git.git_diff_fullscreen = true;
    app.git.git_diff_half_fullscreen = false;
    app.git.show_git_copy_modal = true;
    app.git.git_focused_file = Some("src/a.rs".to_string());
    app.git.selected_branch = Some("shiju".into());
    app.git.selected_git_worktree_directory = Some("/workspace/alpha".into());

    let state_b = MainWindowState::for_new_window(&app);
    assert_eq!(state_b.model, "openai/gpt-5");
    assert_eq!(state_b.reasoning_effort, Some(ReasoningEffortDto::High));
    assert_eq!(state_b.acp_agent.as_deref(), Some("codex"));
    assert!(state_b.navigation_sidebar.work_sidebar_collapsed);
    assert_eq!(state_b.layout_drag.file_manager_width, 320.0);
    assert!(state_b.parked_project_tab_sessions.is_empty());
    assert_eq!(state_b.session_rename_id, None);
    assert!(state_b.session_rename_value.is_empty());
    assert!(!state_b.git.git_diff_fullscreen);
    assert!(!state_b.git.git_diff_half_fullscreen);
    assert!(!state_b.git.show_git_copy_modal);
    assert_eq!(state_b.git.git_focused_file, None);
    assert_eq!(state_b.git.selected_branch, None);
    assert_eq!(state_b.git.selected_git_worktree_directory, None);

    app.insert_secondary_window(win_b, state_b);
    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_b))));

    assert_eq!(app.main_window_id, Some(win_b));
    assert_eq!(app.session_state.model, "openai/gpt-5");
    assert_eq!(app.session_state.reasoning_effort, Some(ReasoningEffortDto::High));
    assert_eq!(app.session_state.acp_agent.as_deref(), Some("codex"));
    assert!(app.session_state.parked_project_tab_sessions.is_empty());
    assert_eq!(app.session_state.session_rename_id, None);
    assert!(app.session_state.session_rename_value.is_empty());
    assert!(!app.git.git_diff_fullscreen);
    assert!(!app.git.git_diff_half_fullscreen);
    assert!(!app.git.show_git_copy_modal);
    assert_eq!(app.git.git_focused_file, None);

    app.navigation_tabs.project_path = Some("/workspace/beta".to_string());
    app.git.selected_branch = Some("main".into());
    app.git.selected_git_worktree_directory = Some("/workspace/beta".into());
    app.session_state.model = "anthropic/claude-sonnet".to_string();
    app.session_state.reasoning_effort = Some(ReasoningEffortDto::Low);
    app.session_state.acp_agent = Some("claude-code".to_string());
    app.session_state
        .parked_project_tab_sessions
        .insert("/workspace/beta".to_string(), "sess-parked-b".to_string());
    app.session_state.session_rename_id = Some("sess-b".to_string());
    app.session_state.session_rename_value = "重命名 B".to_string();
    app.git.git_diff_fullscreen = false;
    app.git.git_diff_half_fullscreen = true;
    app.git.show_git_copy_modal = false;
    app.git.git_focused_file = Some("src/b.rs".to_string());

    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_a))));
    assert_eq!(app.main_window_id, Some(win_a));
    assert_eq!(app.session_state.model, "openai/gpt-5");
    assert_eq!(app.session_state.reasoning_effort, Some(ReasoningEffortDto::High));
    assert_eq!(app.session_state.acp_agent.as_deref(), Some("codex"));
    assert_eq!(
        app.session_state.parked_project_tab_sessions.get("/workspace/alpha").map(String::as_str),
        Some("sess-parked-a"),
    );
    assert!(!app.session_state.parked_project_tab_sessions.contains_key("/workspace/beta"));
    assert_eq!(app.session_state.session_rename_id.as_deref(), Some("sess-a"));
    assert_eq!(app.session_state.session_rename_value, "重命名 A");
    assert!(app.git.git_diff_fullscreen);
    assert!(!app.git.git_diff_half_fullscreen);
    assert!(app.git.show_git_copy_modal);
    assert_eq!(app.git.git_focused_file.as_deref(), Some("src/a.rs"));
    assert_eq!(app.git.selected_branch.as_deref(), Some("shiju"));
    assert_eq!(app.git.selected_git_worktree_directory.as_deref(), Some("/workspace/alpha"));

    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_b))));
    assert_eq!(app.main_window_id, Some(win_b));
    assert_eq!(app.session_state.model, "anthropic/claude-sonnet");
    assert_eq!(app.session_state.reasoning_effort, Some(ReasoningEffortDto::Low));
    assert_eq!(app.session_state.acp_agent.as_deref(), Some("claude-code"));
    assert_eq!(
        app.session_state.parked_project_tab_sessions.get("/workspace/beta").map(String::as_str),
        Some("sess-parked-b"),
    );
    assert!(!app.session_state.parked_project_tab_sessions.contains_key("/workspace/alpha"));
    assert_eq!(app.session_state.session_rename_id.as_deref(), Some("sess-b"));
    assert_eq!(app.session_state.session_rename_value, "重命名 B");
    assert!(!app.git.git_diff_fullscreen);
    assert!(app.git.git_diff_half_fullscreen);
    assert!(!app.git.show_git_copy_modal);
    assert_eq!(app.git.git_focused_file.as_deref(), Some("src/b.rs"));
    assert_eq!(app.git.selected_branch.as_deref(), Some("main"));
    assert_eq!(app.git.selected_git_worktree_directory.as_deref(), Some("/workspace/beta"));
}

#[test]
fn sync_active_window_session_cache_updates_shared_session_after_background_stream() {
    use crate::app::models::{ChatMessage, ChatRole};
    use std::sync::Arc;

    let (mut app, _) = App::new();
    let win_a = iced::window::Id::unique();
    let win_b = iced::window::Id::unique();
    let session_id = "sess-shared".to_string();

    let initial_user = ChatMessage {
        role: ChatRole::User,
        content: "hello".to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    };

    app.register_primary_window(win_a);
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![initial_user.clone()];
    app.chat_view.chat_message_ids = vec![Some("msg-1".to_string())];

    let mut state_b = MainWindowState::for_new_window(&app);
    state_b.active_session_id = Some(session_id.clone());
    state_b.chat_view.chat = vec![initial_user.clone()];
    state_b.chat_view.chat_message_ids = vec![Some("msg-1".to_string())];
    app.insert_secondary_window(win_b, state_b);

    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_b))));

    let streamed_reply = ChatMessage {
        role: ChatRole::Assistant,
        content: "streamed reply".to_string(),
        model: Some("openai/gpt-5".to_string()),
        think_timing: Vec::new(),
        processing_timing: None,
    };
    app.chat_view.chat.push(streamed_reply.clone());
    app.chat_view.chat_message_ids.push(Some("msg-2".to_string()));

    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_a))));
    assert_eq!(app.chat_view.chat.len(), 2);
    assert_eq!(app.chat_view.chat[1].content, "streamed reply");
    assert_eq!(
        app.chat_view.chat_message_ids,
        vec![Some("msg-1".to_string()), Some("msg-2".to_string())],
    );

    // Same-length cache update (e.g. background stream populated final message IDs)
    let updated_reply = ChatMessage {
        role: ChatRole::Assistant,
        content: "streamed reply".to_string(),
        model: Some("openai/gpt-5".to_string()),
        think_timing: Vec::new(),
        processing_timing: None,
    };
    app.session_state
        .session_chat_cache
        .insert(session_id.clone(), Arc::from(vec![initial_user, updated_reply]));
    app.session_state.session_chat_message_id_cache.insert(
        session_id,
        vec![Some("msg-1".to_string()), Some("msg-2-final".to_string())],
    );

    app.sync_active_window_session_cache();
    assert_eq!(
        app.chat_view.chat_message_ids,
        vec![Some("msg-1".to_string()), Some("msg-2-final".to_string())],
    );
}
