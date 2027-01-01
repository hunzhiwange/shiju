use std::sync::Arc;

use super::*;
#[cfg(not(target_arch = "wasm32"))]
use crate::app::preview::PreviewTab;
use crate::app::state::{AcpHistoryReplayMode, SessionRuntimeState};

fn test_app() -> App {
    App::new().0
}

fn window_id() -> iced::window::Id {
    iced::window::Id::unique()
}

fn subscription_builds(app: &App) {
    let _subscription = app.subscription();
}

#[cfg(not(target_arch = "wasm32"))]
fn preview_tab(path: &str) -> PreviewTab {
    PreviewTab {
        path: path.to_string(),
        standalone_project_root: None,
        title: "main.rs".to_string(),
        content: "fn main() {}\n".to_string(),
        is_dirty: false,
        truncated: false,
        read_only: false,
        auto_save_revision: 0,
        editor: crate::app::components::editor::Editor::new("fn main() {}", "rust"),
        scroll_id: iced::widget::Id::unique(),
        lsp_server_key: Some("rust-analyzer"),
        lsp_uri: Some("file:///workspace/src/main.rs".to_string()),
        lsp_language_id: Some("rust".to_string()),
    }
}

fn agent_request(id: u64, session: &str) -> Arc<crate::app::AgentRequest> {
    Arc::new(crate::app::AgentRequest {
        collaboration: None,
        knowledge: None,
        media_model: None,
        id,
        session: session.to_string(),
        query: "hello".to_string(),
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
        acp_history_mode: AcpHistoryReplayMode::Discard,
        acp_recent_count: 0,
        full_access_enabled: Some(false),
        resume_history_only: false,
        workflow_mode_enabled: false,
        goal_mode_enabled: false,
        history: Vec::new(),
    })
}

#[test]
fn subscription_builds_default_and_polling_states() {
    let mut app = test_app();
    subscription_builds(&app);

    app.session_state.question_modal_request_id = Some("question".to_string());
    app.session_state.permission_modal_request_id = Some("permission".to_string());
    app.task_pet_window_id = Some(window_id());
    subscription_builds(&app);

    app.session_state.active_session_id = Some("active".to_string());
    app.session_state
        .session_runtime_states
        .insert("active".to_string(), SessionRuntimeState::new());
    app.session_state
        .session_runtime_states
        .get_mut("active")
        .unwrap()
        .request_lifecycle
        .is_requesting = true;
    subscription_builds(&app);
}

#[test]
fn requesting_sessions_animate_on_conversation_screen_and_stop_when_idle() {
    let mut app = test_app();
    app.navigation_tabs.screen = Screen::Project;
    app.session_state.active_session_id = Some("active".to_string());
    assert!(!needs_activity_animation_tick(&app, false));

    let mut active = SessionRuntimeState::new();
    active.request_lifecycle.is_requesting = true;
    app.session_state.session_runtime_states.insert("active".to_string(), active);
    assert!(needs_activity_animation_tick(&app, false));
    app.session_state
        .session_runtime_states
        .get_mut("active")
        .unwrap()
        .request_lifecycle
        .is_requesting = false;
    assert!(!needs_activity_animation_tick(&app, false));

    let mut background = SessionRuntimeState::new();
    background.request_lifecycle.is_requesting = true;
    app.session_state.session_runtime_states.insert("background".to_string(), background);
    assert!(needs_activity_animation_tick(&app, false));
    app.navigation_tabs.screen = Screen::TaskBoard;
    assert!(!needs_activity_animation_tick(&app, false));
    assert!(needs_activity_animation_tick(&app, true));
}

#[test]
fn subscription_builds_agent_runtime_states() {
    let mut app = test_app();
    app.session_state.active_session_id = Some("active".to_string());

    let mut active_runtime = SessionRuntimeState::new();
    active_runtime.request_lifecycle.active_agent_request = Some(agent_request(1, "active"));
    app.session_state.session_runtime_states.insert("active".to_string(), active_runtime);

    let mut inactive_runtime = SessionRuntimeState::new();
    inactive_runtime.request_lifecycle.active_agent_request = Some(agent_request(2, "inactive"));
    app.session_state.session_runtime_states.insert("inactive".to_string(), inactive_runtime);

    subscription_builds(&app);
}

#[test]
fn workflow_run_subscription_is_active_only_while_running() {
    let mut app = test_app();
    assert!(workflow_run_subscription_request(&app).is_none());

    app.workflow_state.begin_saved_app_run(
        "workflow-1".to_string(),
        "hello".to_string(),
        [("topic".to_string(), serde_json::json!("rust"))].into(),
    );
    let request =
        workflow_run_subscription_request(&app).expect("running workflow should subscribe");
    assert_eq!(request.uuid, "workflow-1");
    assert_eq!(request.query, "hello");
    assert_eq!(request.inputs.get("topic"), Some(&serde_json::json!("rust")));
    assert_eq!(request.user, "desktop-workflow");

    app.workflow_state.finish_saved_app_run();
    assert!(workflow_run_subscription_request(&app).is_none());
}

#[test]
fn subscription_builds_task_board_ui_tick() {
    let mut app = test_app();

    app.terminal.is_visible = true;
    subscription_builds(&app);

    app.navigation_tabs.screen = Screen::TaskBoard;
    subscription_builds(&app);
}

#[test]
fn project_subscription_does_not_schedule_periodic_task_or_session_refresh() {
    let source = include_str!("app_subscription.rs");

    assert!(!source.contains(".map(|_| Message::TaskBoard(message::TaskBoardMessage::LoadTasks))"));
    assert!(!source.contains("ProjectMessage::ProjectSessionsRefreshTick"));
}

#[test]
fn subscription_builds_settings_ticks() {
    let mut app = test_app();

    app.navigation_panels.show_settings = true;
    app.provider_settings.models_syncing = true;
    subscription_builds(&app);
}

#[test]
fn acp_diagnostic_animation_ticks_only_while_settings_are_visible_and_test_is_running() {
    let mut app = test_app();
    app.navigation_tabs.screen = crate::app::Screen::Home;
    app.task_pet_window_id = None;
    app.navigation_panels.show_settings = true;
    app.acp_settings.diagnostic_id = Some("diagnostic".into());
    assert!(super::needs_activity_animation_tick(&app, false));
    app.navigation_panels.show_settings = false;
    assert!(!super::needs_activity_animation_tick(&app, false));
    app.navigation_panels.show_system_settings = true;
    assert!(super::needs_activity_animation_tick(&app, false));
    app.navigation_panels.show_system_settings = false;
    app.navigation_panels.show_settings = true;
    app.acp_settings.diagnostic_id = None;
    assert!(!super::needs_activity_animation_tick(&app, false));
}

#[test]
fn subscription_builds_workflow_and_update_progress_states() {
    let mut app = test_app();
    let (_progress_tx, progress_rx) = std::sync::mpsc::channel();
    app.update_panel.app_update_progress_rx = Some(progress_rx);
    app.workflow_state.begin_saved_app_run(
        "workflow-1".to_string(),
        "hello".to_string(),
        Default::default(),
    );

    subscription_builds(&app);

    app.update_panel.app_update_progress_rx = None;
    app.workflow_state.finish_saved_app_run();
    subscription_builds(&app);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn subscription_builds_preview_lsp_enabled_and_disabled_states() {
    let mut app = test_app();
    app.preview_state.lsp_disabled = false;
    app.navigation_tabs.active_preview_path = None;
    assert_eq!(preview_lsp_interval(&app), None);

    let path = "/workspace/src/main.rs";
    app.navigation_tabs.active_preview_path = Some(path.to_string());
    app.navigation_tabs.preview_tabs.push(preview_tab(path));

    assert_eq!(preview_lsp_interval(&app), None);
    app.preview_state.lsp_hover_hide_deadline = Some(std::time::Instant::now());
    assert!(preview_lsp_interval(&app).is_some());
    subscription_builds(&app);

    app.preview_state.lsp_disabled = true;
    assert_eq!(preview_lsp_interval(&app), None);
    subscription_builds(&app);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn preview_lsp_polls_quickly_only_for_a_focused_visible_attached_editor() {
    use std::time::{Duration, Instant};

    struct Client;
    impl iced_code_editor::LspClient for Client {}

    let mut app = test_app();
    let path = "/workspace/src/main.rs";
    app.navigation_tabs.screen = Screen::Preview;
    app.navigation_tabs.active_preview_path = Some(path.to_string());
    app.navigation_tabs.preview_tabs = vec![preview_tab(path)];
    app.preview_state.lsp_disabled = false;
    app.work_browser.window_focused = true;
    let background = Some(Duration::from_millis(250));
    let interactive = Some(Duration::from_millis(33));

    assert_eq!(preview_lsp_interval(&app), None);
    app.navigation_tabs.preview_tabs[0].editor.attach_lsp(
        Box::new(Client),
        iced_code_editor::LspDocument::new("file:///workspace/src/main.rs", "rust"),
    );
    assert_eq!(preview_lsp_interval(&app), interactive);

    app.preview_state.lsp_hover_pending = Some(desktop_editor::preview::LspHoverPending {
        path: path.to_string(),
        position: iced_code_editor::LspPosition { line: 0, character: 0 },
        point: iced::Point::ORIGIN,
        ready_at: Instant::now(),
    });
    app.work_browser.window_focused = false;
    assert_eq!(preview_lsp_interval(&app), background);
    app.work_browser.window_focused = true;
    assert_eq!(preview_lsp_interval(&app), interactive);
    let _ = message::preview::tick_lsp(&mut app);
    assert!(app.preview_state.lsp_hover_pending.is_none());

    app.navigation_panels.show_system_settings = true;
    assert_eq!(preview_lsp_interval(&app), background);
    app.navigation_panels.show_system_settings = false;
    assert_eq!(preview_lsp_interval(&app), interactive);
    app.navigation_tabs.screen = Screen::Home;
    assert_eq!(preview_lsp_interval(&app), background);
}

#[test]
fn mini_companion_only_ticks_activity_when_visible() {
    let mut app = test_app();
    app.navigation_tabs.screen = Screen::Home;
    app.task_pet_window_id = Some(window_id());
    app.companion_navigation.task_pet_visible = true;
    assert!(needs_activity_animation_tick(&app, false));
    app.companion_navigation.task_pet_visible = false;
    assert!(!needs_activity_animation_tick(&app, false));
    app.companion_navigation.task_pet_visible = true;
    app.pet_state.task_pet_avatar_kind = crate::app::state::TaskPetAvatarKind::None;
    assert!(!needs_activity_animation_tick(&app, false));
    app.pet_state.task_pet_items = desktop_task_board::acceptance::items(1);
    assert!(needs_activity_animation_tick(&app, false));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn inactive_main_window_only_animates_the_visible_companion() {
    let mut app = test_app();
    app.task_pet_window_id = None;
    app.work_browser.window_focused = false;
    assert!(!needs_activity_animation_tick(&app, true));
    app.task_pet_window_id = Some(window_id());
    app.companion_navigation.task_pet_visible = true;
    assert!(needs_activity_animation_tick(&app, false));
    app.companion_navigation.task_pet_visible = false;
    assert!(!needs_activity_animation_tick(&app, false));
    app.work_browser.window_focused = true;
    assert!(needs_activity_animation_tick(&app, true));
}

#[test]
fn cron_history_polling_stops_when_page_is_hidden() {
    use crate::app::Screen;
    use crate::app::state::CronSettingsTab;
    use iced::advanced::subscription::into_recipes;
    let mut app = test_app();
    app.navigation_tabs.screen = Screen::Cron;
    app.cron_settings.active_tab = CronSettingsTab::History;
    assert_eq!(into_recipes(cron_history_subscription(&app)).len(), 1);
    app.navigation_panels.show_system_settings = true;
    assert!(into_recipes(cron_history_subscription(&app)).is_empty());
    app.navigation_panels.show_system_settings = false;
    app.cron_settings.active_tab = CronSettingsTab::Jobs;
    assert!(into_recipes(cron_history_subscription(&app)).is_empty());
    app.cron_settings.active_tab = CronSettingsTab::History;
    app.navigation_tabs.screen = Screen::Project;
    assert!(into_recipes(cron_history_subscription(&app)).is_empty());
}

#[test]
fn map_global_event_wraps_window_scoped_interactions_with_source_window_id() {
    let win_b = window_id();

    let key_msg = map_global_event(
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            modified_key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            physical_key: iced::keyboard::key::Physical::Code(
                iced::keyboard::key::Code::Escape,
            ),
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::default(),
            text: None,
            repeat: false,
        }),
        iced::event::Status::Ignored,
        win_b,
    )
    .expect("escape event should map");
    match key_msg {
        Message::Batch(items) => {
            assert!(!items.is_empty());
            assert!(items.iter().any(|item| matches!(
                item,
                Message::TaskBoard(__inner)
             if matches!(__inner.as_ref(), message::TaskBoardMessage::ContextMenuClosed))));
            assert!(items.iter().any(|item| matches!(
                item,
                Message::ForWindow(id, inner)
                    if *id == win_b
                        && matches!(inner.as_ref(), Message::View(__inner) if matches!(__inner.as_ref(), message::ViewMessage::GlobalKeyPressed(..)))
            )));
            for item in &items {
                match item {
                    Message::TaskBoard(board)
                        if matches!(board.as_ref(), message::TaskBoardMessage::ContextMenuClosed) =>
                    {
                    }
                    Message::ForWindow(id, _) => assert_eq!(*id, win_b),
                    other => panic!("unexpected item in escape batch: {other:?}"),
                }
            }
        }
        other => panic!("expected Message::Batch for escape key, got {other:?}"),
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let voice_msg = adapt_global_event(
            win_b,
            desktop_navigation::global_events::Message::VoiceChatInterrupt,
        );
        assert!(matches!(voice_msg, Message::Voice(__inner) if matches!(__inner.as_ref(), message::voice::Event::ChatInterrupt)));
    }

    let unfocused_batch = adapt_global_event(
        win_b,
        desktop_navigation::global_events::Message::Batch(vec![
            desktop_navigation::global_events::Message::FileTreeDragCancel,
            desktop_navigation::global_events::Message::WindowUnfocused(win_b),
        ]),
    );
    match unfocused_batch {
        Message::Batch(items) => {
            assert_eq!(items.len(), 2);
            assert!(matches!(
                &items[0],
                Message::ForWindow(id, inner)
                    if *id == win_b
                        && matches!(inner.as_ref(), Message::Project(__inner) if matches!(__inner.as_ref(), message::ProjectMessage::FileTreeDragCancel))
            ));
            assert!(matches!(
                &items[1],
                Message::View(view)
                    if matches!(view.as_ref(), message::ViewMessage::WindowUnfocused(id) if *id == win_b)
            ));
        }
        other => panic!("expected Message::Batch, got {other:?}"),
    }

    let drop_msg = map_global_event(
        iced::Event::Window(iced::window::Event::FileDropped(std::path::PathBuf::from(
            "/workspace/README.md",
        ))),
        iced::event::Status::Ignored,
        win_b,
    )
    .expect("file drop event should map");
    assert!(matches!(
        drop_msg,
        Message::ForWindow(id, inner)
            if id == win_b
                && matches!(inner.as_ref(), Message::View(__inner) if matches!(__inner.as_ref(), message::ViewMessage::DroppedFilePath(_)))
    ));

    let focused_msg = map_global_event(
        iced::Event::Window(iced::window::Event::Focused),
        iced::event::Status::Ignored,
        win_b,
    )
    .expect("focus event should map");
    assert!(matches!(
        focused_msg,
        Message::View(view)
            if matches!(view.as_ref(), message::ViewMessage::WindowFocused(id) if *id == win_b)
    ));

    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut ownership = crate::app::webview_runtime::WindowWebviewOwnership::default();
        let win_a = window_id();
        ownership.attach(win_a);
        assert!(ownership.is_attached_to(win_a));
        assert!(!ownership.is_attached_to(win_b));
        assert!(!ownership.detach_window(win_b));
        assert_eq!(ownership.owner(), Some(win_a));
        assert!(ownership.detach_window(win_a));
        assert_eq!(ownership.owner(), None);
    }
}

#[test]
fn map_global_event_drops_idle_cursor_move_and_forwards_while_dragging() {
    let win = window_id();
    let move_event = iced::Event::Mouse(iced::mouse::Event::CursorMoved {
        position: iced::Point::new(128.0, 256.0),
    });

    assert!(map_global_event(move_event.clone(), iced::event::Status::Ignored, win).is_none());

    let tracked = map_global_event_tracking_pointer(
        move_event,
        iced::event::Status::Ignored,
        win,
    )
    .expect("drag tracking should forward PointerMoved");
    assert!(matches!(
        tracked,
        Message::ForWindow(id, inner)
            if id == win
                && matches!(inner.as_ref(), Message::View(__inner) if matches!(__inner.as_ref(), message::ViewMessage::PointerMoved(128.0, 256.0)))
    ));
}

#[test]
fn needs_global_pointer_move_tracks_active_drag_states() {
    let mut app = test_app();
    assert!(!app.needs_global_pointer_move());

    app.layout_drag.dragging_settings = true;
    assert!(app.needs_global_pointer_move());
    app.layout_drag.dragging_settings = false;
    assert!(!app.needs_global_pointer_move());

    app.navigation_workspace.dragging_work_split = true;
    assert!(app.needs_global_pointer_move());
    app.navigation_workspace.dragging_work_split = false;

    app.pet_state.task_pet_dragging = true;
    assert!(app.needs_global_pointer_move());
    app.pet_state.task_pet_dragging = false;

    #[cfg(not(target_arch = "wasm32"))]
    {
        app.terminal.is_dragging = true;
        assert!(app.needs_global_pointer_move());
        app.terminal.is_dragging = false;
    }

    assert!(!app.needs_global_pointer_move());
}
