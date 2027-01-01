use crate::app::message::{GeneralSettingsMessage, SettingsMessage, ViewMessage};
use crate::app::state::window_state::MainWindowState;
use crate::app::{App, Message, Screen};

fn sample_session(id: &str, directory: &str, title: &str) -> session_info::Info {
    session_info::Info {
        id: id.to_owned(),
        slug: format!("{id}-slug"),
        project_id: format!("proj-{id}"),
        directory: directory.to_owned(),
        parent_id: None,
        summary: None,
        share: None,
        title: title.to_owned(),
        version: "0.0.0".to_owned(),
        time: session_info::TimeInfo { created: 1, updated: 2, compacting: None, archived: None },
        permission: None,
        fork_execution_started: None,
        revert: None,
    }
}

#[test]
fn two_main_windows_isolate_project_session_titles_and_views() {
    let (mut app, _) = App::new();
    #[cfg(not(target_arch = "wasm32"))]
    {
        app.startup_state = crate::app::state::NativeStartupState::Ready;
    }

    let win_a = iced::window::Id::unique();
    let win_b = iced::window::Id::unique();
    app.register_window_ids(win_a, None);

    app.session_state.sessions.push(sample_session("ses-a", "/workspace/shiju", "重构主窗口"));
    app.session_state.sessions.push(sample_session("ses-b", "/workspace/vibe-game", "渲染测试"));

    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/workspace/shiju".to_owned());
    app.session_state.active_session_id = Some("ses-a".to_owned());

    let mut state_b = MainWindowState::new_default();
    state_b.navigation_tabs.screen = Screen::Project;
    state_b.navigation_tabs.project_path = Some("/workspace/vibe-game".to_owned());
    state_b.active_session_id = Some("ses-b".to_owned());
    app.insert_secondary_window(win_b, state_b);

    assert_eq!(app.title_for_window(win_a), "shiju — 重构主窗口");
    assert_eq!(app.title_for_window(win_b), "vibe-game — 渲染测试");

    let snap_a = app.window_snapshot(win_a).expect("window A snapshot");
    let snap_b = app.window_snapshot(win_b).expect("window B snapshot");
    assert_eq!(snap_a.project_path, Some("/workspace/shiju"));
    assert_eq!(snap_b.project_path, Some("/workspace/vibe-game"));
    assert_eq!(snap_a.active_session_id, Some("ses-a"));
    assert_eq!(snap_b.active_session_id, Some("ses-b"));

    let host = crate::app::WindowHost::new(app);
    std::hint::black_box(host.view_window(win_a));
    std::hint::black_box(host.view_window(win_b));
}

#[test]
fn two_main_windows_share_in_process_session_cache() {
    let (mut app, _) = App::new();
    let win_a = iced::window::Id::unique();
    let win_b = iced::window::Id::unique();
    app.register_window_ids(win_a, None);

    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/workspace/shiju".to_owned());
    app.session_state.active_session_id = Some("shared-ses".to_owned());

    let mut state_b = MainWindowState::new_default();
    state_b.navigation_tabs.screen = Screen::Project;
    state_b.navigation_tabs.project_path = Some("/workspace/shiju".to_owned());
    state_b.active_session_id = Some("shared-ses".to_owned());
    app.insert_secondary_window(win_b, state_b);

    app.session_state.sessions.push(sample_session(
        "shared-ses",
        "/workspace/shiju",
        "共享流会话",
    ));

    assert_eq!(app.title_for_window(win_a), "shiju — 共享流会话");
    assert_eq!(app.title_for_window(win_b), "shiju — 共享流会话");

    app.session_state.sessions[0].title = "实时更新标题".to_owned();
    assert_eq!(app.title_for_window(win_a), "shiju — 实时更新标题");
    assert_eq!(app.title_for_window(win_b), "shiju — 实时更新标题");
}

#[test]
fn focus_switch_updates_native_menu_snapshot_for_active_window() {
    let (mut app, _) = App::new();
    let win_a = iced::window::Id::unique();
    let win_b = iced::window::Id::unique();
    app.register_window_ids(win_a, None);
    app.navigation_tabs.screen = Screen::Project;

    let mut state_b = MainWindowState::new_default();
    state_b.navigation_tabs.screen = Screen::TaskBoard;
    app.insert_secondary_window(win_b, state_b);

    assert_eq!(crate::app::native_menu::snapshot(&app).screen, Screen::Project);

    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_b))));
    assert_eq!(app.main_windows.active_id(), Some(win_b));
    assert_eq!(crate::app::native_menu::snapshot(&app).screen, Screen::TaskBoard);

    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_a))));
    assert_eq!(app.main_windows.active_id(), Some(win_a));
    assert_eq!(crate::app::native_menu::snapshot(&app).screen, Screen::Project);
}

#[test]
fn closing_one_window_preserves_remaining_and_last_window_exits() {
    let (mut app, _) = App::new();
    app.lifecycle.close_to_tray = false;

    let win_a = iced::window::Id::unique();
    app.register_window_ids(win_a, None);
    let _ = app.update(Message::View(Box::new(ViewMessage::OpenNewWindow)));
    assert_eq!(app.main_windows.len(), 2);
    let win_b = app.main_windows.ordered_ids()[1];

    let close_b = app.update(Message::View(Box::new(ViewMessage::WindowClosed(win_b))));
    assert_eq!(close_b.units(), 0);
    assert_eq!(app.main_windows.len(), 1);
    assert_eq!(app.main_windows.active_id(), Some(win_a));
    assert_eq!(app.main_window_id, Some(win_a));

    let close_a = app.update(Message::View(Box::new(ViewMessage::WindowClosed(win_a))));
    assert!(app.main_windows.is_empty());
    assert_eq!(app.main_window_id, None);
    assert!(close_a.units() > 0);
}

#[cfg(any(unix, windows))]
#[test]
fn single_instance_new_window_launch_opens_in_process_window() {
    let _guard = crate::app::TEST_PROCESS_STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _ = crate::app::single_instance::take_window_open_requests();

    let (mut app, _) = App::new();
    let win_a = iced::window::Id::unique();
    app.register_window_ids(win_a, None);
    app.session_state
        .sessions
        .push(sample_session("ses-forwarded", "/workspace/shiju", "转发会话"));

    let unsupported = crate::app::single_instance::receive_arguments(vec![
        "--new-window".into(),
        "--open-project".into(),
        "/workspace/shiju".into(),
        "--open-session".into(),
        "ses-forwarded".into(),
    ])
    .expect("single_instance::receive_arguments should succeed");
    assert!(!unsupported);

    let _ = app.update(Message::Settings(Box::new(SettingsMessage::General(
        GeneralSettingsMessage::InstanceTick,
    ))));
    assert_eq!(app.main_windows.len(), 2);
    let win_b = app.main_windows.ordered_ids()[1];
    let snap_b = app.window_snapshot(win_b).expect("forwarded window snapshot");
    assert_eq!(snap_b.screen, Screen::Project);
    assert_eq!(snap_b.project_path, Some("/workspace/shiju"));
    assert_eq!(snap_b.active_session_id, Some("ses-forwarded"));
}

#[test]
fn background_window_update_preserves_active_picker_and_avoids_model_refresh_loop() {
    let (mut app, _) = App::new();
    let win_a = iced::window::Id::unique();
    let win_b = iced::window::Id::unique();
    app.register_window_ids(win_a, None);
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/workspace/aisdk".to_owned());
    app.model_settings.catalog_directory = Some("/workspace/aisdk".to_owned());
    app.model_settings.loading = false;
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = app.update(Message::WorkbenchProjects(Box::new(
            crate::app::workbench_projects::Event::WorkspacePickerChanged(true),
        )));
        assert!(crate::app::workbench_projects::workspace_picker_open(&app));
    }

    let mut state_b = MainWindowState::new_default();
    state_b.navigation_tabs.screen = Screen::Project;
    state_b.navigation_tabs.project_path = Some("/workspace/beta".to_owned());
    app.insert_secondary_window(win_b, state_b);

    let _ = app.update(Message::ForWindow(
        win_b,
        Box::new(Message::View(Box::new(ViewMessage::PointerMoved(10.0, 20.0)))),
    ));

    assert_eq!(app.main_windows.active_id(), Some(win_a));
    assert_eq!(app.model_settings.catalog_directory.as_deref(), Some("/workspace/aisdk"));
    assert!(!app.model_settings.loading);
    #[cfg(not(target_arch = "wasm32"))]
    assert!(crate::app::workbench_projects::workspace_picker_open(&app));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn workspace_picker_switch_closed_loop_survives_background_and_late_blur_events() {
    use crate::app::state::WorkspaceMode;
    use crate::app::workbench_projects::{Event as ProjectPickerEvent, workspace_picker_open};

    let (mut app, _) = App::new();
    let win_a = iced::window::Id::unique();
    let win_b = iced::window::Id::unique();
    let aisdk = "/workspace/aisdk".to_owned();
    let beta = "/workspace/beta".to_owned();
    let shiju = "/workspace/shiju".to_owned();

    app.register_window_ids(win_a, None);
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some(aisdk.clone());
    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.workspace_state.recent_projects = vec![aisdk.clone(), beta.clone(), shiju.clone()];

    let mut state_b = MainWindowState::for_new_window(&app);
    state_b.navigation_tabs.screen = Screen::Project;
    state_b.navigation_tabs.project_path = Some(beta.clone());
    state_b.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.insert_secondary_window(win_b, state_b);

    let _ = app.update(Message::WorkbenchProjects(Box::new(ProjectPickerEvent::WorkspacePickerChanged(true))));
    assert!(workspace_picker_open(&app));

    // Interleave a background window pointer event and a late blur from window B.
    let _ = app.update(Message::ForWindow(
        win_b,
        Box::new(Message::View(Box::new(ViewMessage::PointerMoved(24.0, 48.0)))),
    ));
    let _ = app.update(Message::View(Box::new(ViewMessage::WindowUnfocused(win_b))));

    assert_eq!(app.main_windows.active_id(), Some(win_a));
    assert!(workspace_picker_open(&app));

    let _ = app.update(Message::WorkbenchProjects(Box::new(ProjectPickerEvent::WorkspaceProjectSelected(
        shiju.clone(),
    ))));
    assert!(!workspace_picker_open(&app));
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(shiju.as_str()));
    assert_eq!(
        app.window_snapshot(win_a).expect("window A snapshot").project_path,
        Some(shiju.as_str()),
    );
    assert_eq!(
        app.window_snapshot(win_b).expect("window B snapshot").project_path,
        Some(beta.as_str()),
    );
}

fn sample_provider_catalog(
    provider_id: &str,
    model_id: &str,
) -> desktop_settings_providers::models::ModelCatalog {
    desktop_settings_providers::models::ModelCatalog {
        providers: vec![crate::app::state::ProviderModelsSummary {
            id: provider_id.into(),
            name: provider_id.into(),
            models: vec![crate::app::state::ModelSummary {
                id: model_id.into(),
                name: model_id.into(),
                enabled: true,
                toolcall: true,
                attachment: true,
                context_limit: 200_000,
                detail: serde_json::json!({"id": model_id, "status": "active"}),
            }],
        }],
        default_model: Some(format!("{provider_id}/{model_id}")),
    }
}

#[test]
fn cross_project_window_focus_switch_hits_model_cache_without_flicker_or_loop() {
    let (mut app, _) = App::new();
    let win_a = iced::window::Id::unique();
    let win_b = iced::window::Id::unique();
    let aisdk = "/workspace/aisdk".to_owned();
    let beta = "/workspace/beta".to_owned();

    app.register_window_ids(win_a, None);
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some(aisdk.clone());

    let mut state_b = MainWindowState::for_new_window(&app);
    state_b.navigation_tabs.screen = Screen::Project;
    state_b.navigation_tabs.project_path = Some(beta.clone());
    app.insert_secondary_window(win_b, state_b);

    // Warm model catalog cache for both project directories.
    let _ = crate::app::message::settings::models_refresh_task(&mut app);
    let _ = app.update(Message::Settings(Box::new(SettingsMessage::ModelsRefreshed(
        Some(aisdk.clone()),
        Ok(sample_provider_catalog("openai", "gpt-5")),
    ))));

    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_b))));
    let _ = app.update(Message::Settings(Box::new(SettingsMessage::ModelsRefreshed(
        Some(beta.clone()),
        Ok(sample_provider_catalog("anthropic", "claude-4")),
    ))));

    // Repeated focus switches between aisdk and beta hit cache immediately without clearing.
    for _ in 0..3 {
        let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_a))));
        assert_eq!(app.model_settings.catalog_directory.as_deref(), Some(aisdk.as_str()));
        assert!(!app.model_settings.loading);
        assert_eq!(app.model_settings.providers.len(), 1);
        assert_eq!(app.model_settings.providers[0].id, "openai");
        assert_eq!(app.model_settings.default_model.as_deref(), Some("openai/gpt-5"));

        let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_b))));
        assert_eq!(app.model_settings.catalog_directory.as_deref(), Some(beta.as_str()));
        assert!(!app.model_settings.loading);
        assert_eq!(app.model_settings.providers.len(), 1);
        assert_eq!(app.model_settings.providers[0].id, "anthropic");
        assert_eq!(app.model_settings.default_model.as_deref(), Some("anthropic/claude-4"));
    }

    // Switch to aisdk and inject a late ModelsRefreshed for beta.
    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_a))));
    let late_task = crate::app::message::settings::update(
        &mut app,
        SettingsMessage::ModelsRefreshed(
            Some(beta.clone()),
            Ok(sample_provider_catalog("anthropic-v2", "claude-4-5")),
        ),
    );
    assert!(iced_runtime::task::into_stream(late_task).is_none());
    assert!(!app.model_settings.loading);
    assert_eq!(app.model_settings.providers[0].id, "openai");
    assert_eq!(app.model_settings.default_model.as_deref(), Some("openai/gpt-5"));

    // Switching back to beta immediately reflects the updated cache entry.
    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_b))));
    assert!(!app.model_settings.loading);
    assert_eq!(app.model_settings.providers.len(), 1);
    assert_eq!(app.model_settings.providers[0].id, "anthropic-v2");
    assert_eq!(app.model_settings.default_model.as_deref(), Some("anthropic-v2/claude-4-5"));
}

#[test]
fn per_window_input_model_isolation_and_shared_session_stream_cache_sync() {
    use crate::app::message::ChatMessage as ChatMsg;
    use crate::app::models::{ChatMessage, ChatRole};
    use iced::widget::text_editor;
    use std::sync::Arc;

    let (mut app, _) = App::new();
    let win_a = iced::window::Id::unique();
    let win_b = iced::window::Id::unique();

    // Part 1: independent input editor text and selected model across two windows.
    app.register_window_ids(win_a, None);
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/workspace/aisdk".to_owned());
    app.session_state.active_session_id = Some("ses-a".to_owned());
    app.session_state.model = "openai/gpt-5".to_owned();
    let _ = app.update(Message::Chat(Box::new(ChatMsg::InputEditorAction(text_editor::Action::Edit(
        text_editor::Edit::Paste(Arc::new("draft in window A".to_owned())),
    )))));

    let mut state_b = MainWindowState::for_new_window(&app);
    state_b.navigation_tabs.screen = Screen::Project;
    state_b.navigation_tabs.project_path = Some("/workspace/beta".to_owned());
    state_b.active_session_id = Some("ses-b".to_owned());
    app.insert_secondary_window(win_b, state_b);

    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_b))));
    app.session_state.model = "anthropic/claude-4".to_owned();
    let _ = app.update(Message::Chat(Box::new(ChatMsg::InputEditorAction(text_editor::Action::Edit(
        text_editor::Edit::Paste(Arc::new("draft in window B".to_owned())),
    )))));

    assert_eq!(app.current_session_runtime().input_editor.text(), "draft in window B");
    assert_eq!(app.session_state.model, "anthropic/claude-4");

    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_a))));
    assert_eq!(app.current_session_runtime().input_editor.text(), "draft in window A");
    assert_eq!(app.session_state.model, "openai/gpt-5");

    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_b))));
    assert_eq!(app.current_session_runtime().input_editor.text(), "draft in window B");
    assert_eq!(app.session_state.model, "anthropic/claude-4");

    // Part 2: when both windows point to the same session and background stream updates cache,
    // focusing back to window A immediately syncs the latest messages.
    let shared_session = "ses-shared-stream".to_owned();
    let initial_user = ChatMessage {
        role: ChatRole::User,
        content: "hello shared".to_owned(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    };

    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_a))));
    app.session_state.active_session_id = Some(shared_session.clone());
    app.chat_view.chat = vec![initial_user.clone()];
    app.chat_view.chat_message_ids = vec![Some("msg-1".to_owned())];

    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_b))));
    app.session_state.active_session_id = Some(shared_session.clone());
    app.chat_view.chat = vec![initial_user.clone()];
    app.chat_view.chat_message_ids = vec![Some("msg-1".to_owned())];

    let streamed_reply = ChatMessage {
        role: ChatRole::Assistant,
        content: "streamed reply from gateway".to_owned(),
        model: Some("anthropic/claude-4".to_owned()),
        think_timing: Vec::new(),
        processing_timing: None,
    };
    app.chat_view.chat.push(streamed_reply.clone());
    app.chat_view.chat_message_ids.push(Some("msg-2".to_owned()));
    app.session_state
        .session_chat_cache
        .insert(shared_session.clone(), Arc::from(vec![initial_user, streamed_reply]));
    app.session_state.session_chat_message_id_cache.insert(
        shared_session,
        vec![Some("msg-1".to_owned()), Some("msg-2".to_owned())],
    );

    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(win_a))));
    assert_eq!(app.chat_view.chat.len(), 2);
    assert_eq!(app.chat_view.chat[1].content, "streamed reply from gateway");
    assert_eq!(
        app.chat_view.chat_message_ids,
        vec![Some("msg-1".to_owned()), Some("msg-2".to_owned())],
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn new_window_launch_open_session_and_exit_hide_all_windows_closed_loop() {
    use crate::app::components::top_bar::menu_actions::NativeMenuAction;
    use iced::futures::StreamExt;
    use std::collections::BTreeSet;

    let (mut app, _) = App::new();
    let win_a = iced::window::Id::unique();
    app.register_window_ids(win_a, None);
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/workspace/aisdk".to_owned());

    // 1. Native menu / Dock "New Window" opens a second window.
    let new_window_msg =
        crate::app::native_menu::resolve_native_menu_action(&app, NativeMenuAction::FileNewWindow)
            .expect("FileNewWindow should resolve to OpenNewWindow");
    let _ = app.update(new_window_msg);
    assert_eq!(app.main_windows.len(), 2);
    let win_b = app.main_windows.ordered_ids()[1];
    assert_eq!(app.main_windows.active_id(), Some(win_b));

    // 2. OpenSessionInNewWindow loads the target project & session without hitting Navigation::Ignore.
    app.session_state.sessions.push(sample_session(
        "ses-target",
        "/workspace/shiju",
        "跨窗目标会话",
    ));
    let open_session_task = app.update(Message::View(Box::new(ViewMessage::OpenSessionInNewWindow {
        session_id: "ses-target".to_owned(),
        directory: "/workspace/shiju".to_owned(),
    })));
    assert!(open_session_task.units() > 0);
    assert_eq!(app.main_windows.len(), 3);
    let win_c = app.main_windows.ordered_ids()[2];
    assert_eq!(app.main_windows.active_id(), Some(win_c));
    let snap_c = app.window_snapshot(win_c).expect("window C snapshot");
    assert_eq!(snap_c.screen, Screen::Project);
    assert_eq!(snap_c.project_path, Some("/workspace/shiju"));
    assert_eq!(snap_c.active_session_id, Some("ses-target"));
    assert_eq!(app.title_for_window(win_c), "shiju — 跨窗目标会话");

    // 3. Quit hides every open main window.
    let expected_windows: BTreeSet<_> = app.main_windows.ordered_ids().iter().copied().collect();
    assert_eq!(expected_windows.len(), 3);
    let quit_task = app.update(Message::Settings(Box::new(SettingsMessage::General(
        GeneralSettingsMessage::TrayQuit,
    ))));
    assert!(app.shutdown_requested);

    let mut hidden_windows = BTreeSet::new();
    let mut actions = iced_runtime::task::into_stream(quit_task).expect("quit task stream");
    while let Some(action) = actions.next().await {
        if let iced_runtime::Action::Window(iced_runtime::window::Action::SetMode(
            id,
            iced::window::Mode::Hidden,
        )) = action
        {
            hidden_windows.insert(id);
            if hidden_windows == expected_windows {
                break;
            }
        }
    }
    assert_eq!(hidden_windows, expected_windows);
}
