use super::*;
use crate::app::state::{ExternalOpenApp, RuntimePlatform};
use serde_json::json;

fn test_app() -> App {
    App::new().0
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn idle_polls_can_preserve_the_focused_frame_but_not_live_progress() {
    let mut app = test_app();
    assert!(app.can_preserve_idle_frame(&Message::PreviewLspTick));
    assert!(
        !app.can_preserve_idle_frame(&Message::View(Box::new(message::ViewMessage::ActivityAnimationTick)))
    );
    app.preview_state.lsp_progress.insert("rust".into(), Default::default());
    assert!(!app.can_preserve_idle_frame(&Message::PreviewLspTick));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn empty_polls_do_not_invalidate_background_windows() {
    use message::{ChatMessage, GeneralSettingsMessage, SettingsMessage, ViewMessage};

    let mut app = test_app();
    let id = iced::window::Id::unique();
    app.register_primary_window(id);
    app.work_browser.window_focused = false;
    for message in [
        Message::None,
        Message::PreviewLspTick,
        Message::GatewayHealthTick,
        Message::Voice(Box::new(message::voice::Event::HotkeyTick)),
        Message::View(Box::new(ViewMessage::ActivityAnimationTick)),
        Message::View(Box::new(ViewMessage::WorkBrowserRuntimeTick)),
        Message::Settings(Box::new(SettingsMessage::General(GeneralSettingsMessage::TrayTick))),
        #[cfg(any(unix, windows))]
        Message::Settings(Box::new(SettingsMessage::General(GeneralSettingsMessage::InstanceTick))),
        Message::Chat(Box::new(ChatMessage::PermissionListLoaded(Ok(Vec::new())))),
        Message::Chat(Box::new(ChatMessage::QuestionListLoaded(Ok(Vec::new())))),
        Message::CliWorkbench(Box::new(crate::app::cli_workbench::Event::TerminalTick)),
    ] {
        redraw::record(&mut app, &message);
    }
    assert!(app.main_windows.take_redraw_requests().is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn routed_updates_coalesce_without_waking_other_windows() {
    use crate::app::state::window_state::MainWindowState;

    let mut app = test_app();
    let first = iced::window::Id::unique();
    let second = iced::window::Id::unique();
    app.register_primary_window(first);
    app.insert_secondary_window(second, MainWindowState::for_new_window(&app));
    let change =
        || wrap_for_window(second, Message::View(Box::new(message::ViewMessage::ToggleSettingsPanel)));
    let _ = app.update(Message::Batch(vec![change(), Message::None, change()]));
    assert_eq!(app.main_windows.take_redraw_requests(), vec![second]);
    assert_eq!(app.main_windows.active_id(), Some(first));

    app.gateway_client_settings.health.insert("gateway".into(), true);
    let health = |healthy| Message::GatewayHealthChecked(vec![("gateway".into(), healthy)]);
    redraw::record(&mut app, &health(true));
    assert!(app.main_windows.take_redraw_requests().is_empty());
    redraw::record(&mut app, &health(false));
    assert_eq!(app.main_windows.take_redraw_requests(), vec![first, second]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn startup_cli_service_result_controls_main_interface_gate() {
    let mut app = test_app();
    assert_eq!(app.startup_state, crate::app::state::NativeStartupState::Starting);

    let _ = app.update(Message::StartupCliServiceBootstrapped(Err("gateway unavailable".into())));
    assert_eq!(app.startup_state, crate::app::state::NativeStartupState::Starting);

    let _ = app.update(Message::StartupCliServiceBootstrapped(Ok(())));
    assert_eq!(app.startup_state, crate::app::state::NativeStartupState::Ready);
}

#[test]
fn apply_project_chat_preferences_preserves_active_session_and_updates_draft() {
    let mut app = test_app();
    app.session_state.active_session_id = Some("active".into());
    let runtime = app.current_session_runtime_mut();
    runtime.model = "session-model".into();
    runtime.acp_agent = Some("session-agent".into());
    app.sync_active_session_preferences();

    app.apply_project_chat_preferences("gpt-test".to_string(), Some("codex".to_string()));

    assert_eq!(app.session_state.model, "gpt-test");

    assert_eq!(app.session_state.acp_agent.as_deref(), Some("session-agent"));
    assert_eq!(app.current_session_runtime().model, "session-model");

    let runtime =
        app.session_state.session_runtime_states.get("__empty__").expect("empty runtime state");
    assert_eq!(runtime.model, "gpt-test");

    assert_eq!(runtime.acp_agent.as_deref(), Some("codex"));
}

#[test]
fn startup_agent_config_reload_rehydrates_gateway_backed_settings() {
    let mut app = test_app();
    app.agents_settings.project_path = Some("/workspace/project".to_string());

    let mut config = config_aggregate::Config::default();
    config.cron.max_run_history = 91;
    config.gateway.port = 19_321;
    config.channels_config.cli = true;
    config.proxy.enabled = true;
    config.acp.insert("claude".to_string(), config_aggregate::AcpAgentConfig::default());

    let _ = app.update(Message::StartupAgentConfigLoaded(Ok(Box::new(config))));

    assert_eq!(app.cron_settings.max_run_history, 91);
    assert_eq!(app.gateway_settings.port, 19_321);
    assert!(app.channels_settings.cli);
    assert!(app.proxy_settings.enabled);
    assert_eq!(app.session_state.acp_agents, ["claude"]);
    assert_eq!(app.agents_settings.project_path.as_deref(), Some("/workspace/project"));
}

#[test]
fn bootstrap_app_config_updates_known_fields_and_clamps_file_manager_width() {
    let mut app = test_app();
    app.navigation_sidebar.work_sidebar_collapsed = true;

    let _ = app.update(Message::BootstrapAppConfig(Ok(Box::new(json!({
        "model": "gpt-next",
        "acp_agent": "codex",
        "show_settings": true,
        "workspace_mode": "work",
        "work_sidebar_collapsed": false,
        "show_file_manager": true,
        "file_manager_width": 9999.0,
        "open_external_app": "cursor",
        "file_tree_expanded": ["src", 7, "crates"]
    })))));

    assert_eq!(app.session_state.model, "gpt-next");

    assert_eq!(app.session_state.acp_agent.as_deref(), Some("codex"));
    assert!(app.navigation_panels.show_settings);
    assert_eq!(app.navigation_mode.workspace_mode, crate::app::state::WorkspaceMode::Work);
    assert!(!app.navigation_sidebar.work_sidebar_collapsed);
    assert!(app.file_manager.show_file_manager);
    assert_eq!(app.layout_drag.file_manager_width, 600.0);
    assert_eq!(app.external_navigation.open_external_app, ExternalOpenApp::Cursor);
    assert_eq!(app.workspace_state.file_tree_expanded, ["src", "crates"]);
    assert!(app.workspace_state.file_tree_expanded_set.contains("src"));
}

#[test]
fn workspace_mode_bootstrap_preserves_current_mode_for_invalid_values() {
    let mut app = test_app();
    app.navigation_mode.workspace_mode = crate::app::state::WorkspaceMode::Work;

    let _ = app.update(Message::BootstrapAppConfig(Ok(Box::new(json!({
        "workspace_mode": "unsupported"
    })))));

    assert_eq!(app.navigation_mode.workspace_mode, crate::app::state::WorkspaceMode::Work);
}

#[test]
fn workspace_mode_bootstrap_accepts_work_mode() {
    let mut app = test_app();

    let _ = app.update(Message::BootstrapAppConfig(Ok(Box::new(json!({
        "workspace_mode": "work"
    })))));

    assert_eq!(app.navigation_mode.workspace_mode, crate::app::state::WorkspaceMode::Work);
}

#[test]
fn startup_app_config_loaded_uses_same_bootstrap_path() {
    let mut app = test_app();
    app.navigation_sidebar.work_sidebar_collapsed = false;

    let _ = app.update(Message::StartupAppConfigLoaded(Ok(Box::new(json!({
        "model": "startup-model",
        "work_sidebar_collapsed": true,
        "file_manager_width": 200.0,
        "open_external_app": "zed"
    })))));

    assert_eq!(app.session_state.model, "startup-model");

    assert!(app.navigation_sidebar.work_sidebar_collapsed);
    assert_eq!(app.layout_drag.file_manager_width, 200.0);
    assert_eq!(app.layout_drag.file_manager_start_width, 200.0);
    assert_eq!(app.external_navigation.open_external_app, ExternalOpenApp::Zed);
}

#[test]
fn bootstrap_app_config_preserves_invalid_values_and_clamps_minimum_width() {
    let mut app = test_app();
    app.session_state.model = "existing-model".to_string();
    app.session_state.acp_agent = Some("existing-agent".to_string());
    app.external_navigation.open_external_app = ExternalOpenApp::VSCode;

    let _ = app.update(Message::BootstrapAppConfig(Ok(Box::new(json!({
        "model": 7,
        "acp_agent": null,
        "auto_max_mode": true,
        "show_settings": true,
        "show_file_manager": true,
        "file_manager_show_changes": true,
        "show_terminal": true,
        "file_manager_width": -50.0,
        "open_external_app": "unsupported",
        "file_tree_expanded": ["src", false, "src"]
    })))));

    assert_eq!(app.session_state.model, "existing-model");

    assert_eq!(app.session_state.acp_agent.as_deref(), Some("existing-agent"));
    assert!(app.navigation_panels.auto_max_mode);
    assert!(app.navigation_panels.show_settings);
    assert!(app.file_manager.show_file_manager);
    assert!(app.file_manager.file_manager_show_changes);
    assert!(app.terminal.is_visible);
    assert_eq!(app.layout_drag.file_manager_width, 130.0);
    assert_eq!(app.layout_drag.file_manager_start_width, 130.0);
    assert_eq!(app.external_navigation.open_external_app, ExternalOpenApp::VSCode);
    assert_eq!(app.workspace_state.file_tree_expanded, ["src", "src"]);
    assert_eq!(app.workspace_state.file_tree_expanded_set.len(), 1);
}

#[test]
fn bootstrap_browser_config_normalizes_invalid_options() {
    let mut app = test_app();
    let mut browser = config_tools::BrowserConfig::default();
    browser.enabled = true;
    browser.allowed_domains = vec!["example.com".to_string(), "docs.example.com".to_string()];
    browser.browser_open = "unsupported".to_string();
    browser.backend = "rust-native".to_string();
    browser.session_name = Some("desk".to_string());
    browser.native_chrome_path = Some("/Applications/Chrome".to_string());
    browser.computer_use.window_allowlist = vec!["Vibe".to_string(), "Terminal".to_string()];
    browser.computer_use.max_coordinate_x = Some(1440);
    browser.computer_use.max_coordinate_y = Some(900);

    let _ = app.update(Message::BootstrapBrowserConfig(Ok(Box::new(browser))));

    assert!(app.browser_settings.enabled);
    assert_eq!(app.browser_settings.allowed_domains_input, "example.com\ndocs.example.com");
    assert_eq!(
        app.browser_settings.browser_open,
        config_tools::BrowserConfig::default().browser_open
    );
    assert_eq!(app.browser_settings.backend, "native");
    assert_eq!(app.browser_settings.session_name_input, "desk");
    assert_eq!(app.browser_settings.native_chrome_path_input, "/Applications/Chrome");
    assert_eq!(app.browser_settings.computer_use_window_allowlist_input, "Vibe, Terminal");
    assert_eq!(app.browser_settings.computer_use_max_coordinate_x_input, "1440");
    assert_eq!(app.browser_settings.computer_use_max_coordinate_y_input, "900");
}

#[test]
fn bootstrap_browser_config_accepts_supported_case_insensitive_options() {
    let mut app = test_app();
    let mut browser = config_tools::BrowserConfig::default();
    browser.browser_open = " NEW_TAB ".to_string();
    browser.backend = " AGENT-BROWSER ".to_string();
    browser.native_headless = false;
    browser.native_webdriver_url = "http://127.0.0.1:9516".to_string();
    browser.computer_use.endpoint = "http://127.0.0.1:9000".to_string();
    browser.computer_use.api_key = Some("placeholder-key".to_string());
    browser.computer_use.timeout_ms = 4_500;
    browser.computer_use.allow_remote_endpoint = true;

    let _ = app.update(Message::BootstrapBrowserConfig(Ok(Box::new(browser))));

    assert_eq!(app.browser_settings.browser_open, "new_tab");
    assert_eq!(app.browser_settings.backend, "agent_browser");
    assert!(!app.browser_settings.native_headless);
    assert_eq!(app.browser_settings.native_webdriver_url, "http://127.0.0.1:9516");
    assert_eq!(app.browser_settings.computer_use_endpoint, "http://127.0.0.1:9000");
    assert_eq!(app.browser_settings.computer_use_api_key_input, "placeholder-key");
    assert_eq!(app.browser_settings.computer_use_timeout_ms_input, "4500");
    assert!(app.browser_settings.computer_use_allow_remote_endpoint);
}

#[test]
fn bootstrap_browser_config_accepts_remaining_supported_modes() {
    let mut app = test_app();
    let mut browser = config_tools::BrowserConfig::default();
    browser.browser_open = " new_window ".to_string();
    browser.backend = " computer-use ".to_string();

    let _ = app.update(Message::BootstrapBrowserConfig(Ok(Box::new(browser))));

    assert_eq!(app.browser_settings.browser_open, "new_window");
    assert_eq!(app.browser_settings.backend, "computer_use");

    let mut browser = config_tools::BrowserConfig::default();
    browser.browser_open = " default ".to_string();
    browser.backend = " auto ".to_string();

    let _ = app.update(Message::StartupBrowserConfigLoaded(Ok(Box::new(browser))));

    assert_eq!(app.browser_settings.browser_open, "default");
    assert_eq!(app.browser_settings.backend, "auto");
}

#[test]
fn bootstrap_system_settings_updates_runtime_timezone_and_normalizes_active_gateway() {
    let mut app = test_app();
    let stale_health_key = "http://stale.example:99/v1/health".to_string();
    app.gateway_client_settings.health.insert(stale_health_key.clone(), true);

    let mut system = config_ui::AppSystemSettingsConfig::default();
    system.terminal_font_family = "Test Mono".to_string();
    system.terminal_font_size = 15.0;
    system.timezone = "America/New_York".to_string();
    system.project_worktree_enabled =
        std::collections::HashMap::from([("/workspace/demo".to_string(), true)]);
    system.dialogue_flow_show_reasoning_summary = false;
    system.dialogue_flow_expand_shell_tool_section = true;
    system.dialogue_flow_expand_edit_tool_section = true;
    system.preview_auto_save = config_ui::PreviewAutoSaveMode::OnWindowChange;
    system.editor_follow_system_theme = false;
    system.app_theme = "missing-theme".to_string();
    system.editor_theme = "missing-editor-theme".to_string();
    system.gateway_client.active_server_id = "remote".to_string();
    system.gateway_client.servers = vec![config_ui::GatewayClientServerConfig {
        id: "remote".to_string(),
        name: "Remote".to_string(),
        host: "  ".to_string(),
        port: 0,
        platform_id: "platform".to_string(),
        company_id: "company".to_string(),
        user_id: "0".to_string(),
        bearer_token: String::new(),
        username: String::new(),
        password: String::new(),
        skey: "placeholder-key".to_string(),
    }];
    let original_theme = app.appearance.app_theme.clone();

    let _ = app.update(Message::BootstrapSystemSettings(Ok(Box::new(system))));

    assert_eq!(app.terminal.font_family, "Test Mono");
    assert_eq!(app.terminal.font_size, 15.0);
    assert_eq!(app.general_settings.chat_timezone, "America/New_York");
    assert_eq!(app.workspace_state.project_worktree_enabled.get("/workspace/demo"), Some(&true));
    assert!(!app.general_settings.dialogue_flow_show_reasoning_summary);
    assert!(app.general_settings.dialogue_flow_expand_shell_tool_section);
    assert!(app.general_settings.dialogue_flow_expand_edit_tool_section);
    assert_eq!(
        app.preview_state.preview_auto_save_mode,
        config_ui::PreviewAutoSaveMode::OnWindowChange
    );
    assert!(!app.appearance.editor_follow_system_theme);
    assert_eq!(app.appearance.app_theme, original_theme);
    assert_eq!(app.appearance.editor_theme, original_theme);
    assert_eq!(app.gateway_client_settings.selected_server_id, "remote");
    assert_eq!(app.gateway_client_settings.host_input, "127.0.0.1");
    assert_eq!(app.gateway_client_settings.port, 1);
    assert_eq!(app.gateway_client_settings.skey_input, "placeholder-key");
    assert!(!app.gateway_client_settings.health.contains_key(&stale_health_key));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn bootstrap_system_settings_applies_lsp_enabled_state() {
    let mut app = test_app();
    app.preview_state.lsp_disabled = true;
    let mut system = config_ui::AppSystemSettingsConfig::default();
    system.lsp_enabled = true;

    app.apply_bootstrap_system_settings(system.clone());

    assert!(!app.preview_state.lsp_disabled);

    system.lsp_enabled = false;
    app.apply_bootstrap_system_settings(system);

    assert!(app.preview_state.lsp_disabled);
}

#[test]
fn app_bootstrap_preserves_custom_items_and_adds_missing_builtin_git_actions() {
    let mut app = test_app();
    let mut system = config_ui::AppSystemSettingsConfig::default();
    system.quick_messages = vec![config_ui::QuickMessageConfig {
        text: "提交当前分支".to_string(),
        group: config_ui::QuickMessageGroup::Git,
        kind: config_ui::QuickMessageKind::Message,
    }];

    let _ = app.update(Message::BootstrapSystemSettings(Ok(Box::new(system.clone()))));

    let mut expected = config_ui::builtin_general_quick_messages();
    expected.extend(system.quick_messages.clone());
    expected.extend(config_ui::builtin_git_quick_messages());
    assert_eq!(app.general_settings.quick_messages, expected);

    system.quick_messages.clear();
    let _ = app.update(Message::BootstrapSystemSettings(Ok(Box::new(system))));

    assert!(app.general_settings.quick_messages.is_empty());
}

#[test]
fn failed_bootstrap_results_preserve_existing_state() {
    let mut app = test_app();
    app.session_state.model = "existing-model".to_string();
    app.session_state.acp_agents = vec!["existing-agent".to_string()];
    app.session_state.archived_session_ids =
        std::collections::HashSet::from(["existing-session".to_string()]);
    app.external_navigation.open_external_app = ExternalOpenApp::Cursor;

    let _ = app.update(Message::BootstrapAppConfig(Err("app config unavailable".to_string())));
    let _ =
        app.update(Message::BootstrapSystemSettings(Err("system config unavailable".to_string())));
    let _ =
        app.update(Message::BootstrapBrowserConfig(Err("browser config unavailable".to_string())));
    let _ = app.update(Message::BootstrapAcpAgentsLoaded(Err("agents unavailable".to_string())));
    let _ = app.update(Message::BootstrapArchivedSessions(Err("archive unavailable".to_string())));
    let _ = app.update(Message::ExternalAppsLoaded(Err("apps unavailable".to_string())));

    assert_eq!(app.session_state.model, "existing-model");
    assert_eq!(app.session_state.acp_agents, ["existing-agent"]);
    assert_eq!(app.session_state.archived_session_ids.len(), 1);
    assert!(app.session_state.archived_session_ids.contains("existing-session"));
    assert_eq!(app.external_navigation.open_external_app, ExternalOpenApp::Cursor);
}

#[test]
fn update_loads_acp_agents_and_archived_sessions() {
    let mut app = test_app();
    app.navigation_tabs.project_path = Some("/workspace/app".to_string());

    let _ = app.update(Message::BootstrapAcpAgentsLoaded(Ok(vec![
        "zeta".to_string(),
        "codex".to_string(),
        "alpha".to_string(),
    ])));
    assert_eq!(app.session_state.acp_agents, ["codex", "alpha", "zeta"]);

    let archived = std::collections::HashSet::from(["session-1".to_string()]);
    let _ = app.update(Message::BootstrapArchivedSessions(Ok(Box::new(archived.clone()))));
    assert_eq!(app.session_state.archived_session_ids, archived);
}

#[test]
fn update_handles_external_apps_and_session_preview_errors() {
    let mut app = test_app();
    app.session_state.session_previews =
        std::collections::HashMap::from([("session".to_string(), "preview".to_string())]);

    let _ = app.update(Message::ExternalAppsLoaded(Ok(Box::new(
        gateway_desktop_settings::ExternalAppsStateDto {
            platform: Some("windows".to_string()),
            apps: vec![("powershell".to_string(), true)],
        },
    ))));
    assert_eq!(app.open_external_platform, Some(RuntimePlatform::Windows));
    assert_eq!(app.external_navigation.open_external_app, ExternalOpenApp::PowerShell);

    let _ = app.update(Message::SessionPreviewsLoaded(Err("offline".to_string())));
    assert!(app.session_state.session_previews.is_empty());
    assert!(app.notification_state.notifications.iter().any(|notification| {
        notification.message.contains("Failed to load session previews: offline")
    }));
}

#[test]
fn session_previews_loaded_builds_only_non_empty_content() {
    let mut app = test_app();
    let previews = vec![
        crate::app::models::ChatSessionMeta {
            id: "kept".to_string(),
            title: "Kept".to_string(),
            updated_ms: 1,
            message_count: 2,
            call_count: 0,
            last_content: Some(" first line\nsecond line ".to_string()),
        },
        crate::app::models::ChatSessionMeta {
            id: "empty".to_string(),
            title: "Empty".to_string(),
            updated_ms: 2,
            message_count: 1,
            call_count: 0,
            last_content: Some("   ".to_string()),
        },
        crate::app::models::ChatSessionMeta {
            id: "missing".to_string(),
            title: "Missing".to_string(),
            updated_ms: 3,
            message_count: 0,
            call_count: 0,
            last_content: None,
        },
    ];

    let _ = app.update(Message::SessionPreviewsLoaded(Ok(previews)));

    assert_eq!(app.session_state.session_previews.len(), 1);
    assert_eq!(
        app.session_state.session_previews.get("kept").map(String::as_str),
        Some("first line")
    );
}

#[test]
fn gateway_health_checked_retains_known_servers_and_ignores_unknown_results() {
    let mut app = test_app();
    let server = crate::app::state::GatewayClientServerDraft {
        id: "known".to_string(),
        name: "Known".to_string(),
        host: "gateway.example".to_string(),
        port: 4242,
        platform_id: "platform".to_string(),
        company_id: "company".to_string(),
        user_id: "0".to_string(),
        skey: String::new(),
    };
    let known_key = crate::app::message::gateway_health::server_health_key(&server)
        .expect("known server has a health key");
    let stale_key = "http://stale.example:99/v1/health".to_string();
    app.gateway_client_settings.servers = vec![server];
    app.gateway_client_settings.health.insert(known_key.clone(), false);
    app.gateway_client_settings.health.insert(stale_key.clone(), true);

    let _ = app.update(Message::GatewayHealthChecked(vec![
        (known_key.clone(), true),
        (stale_key.clone(), false),
    ]));

    assert_eq!(app.gateway_client_settings.health.len(), 1);
    assert_eq!(app.gateway_client_settings.health.get(&known_key), Some(&true));
    assert!(!app.gateway_client_settings.health.contains_key(&stale_key));
}

#[test]
fn selected_gateway_health_transition_triggers_only_when_becoming_healthy() {
    let mut app = test_app();
    let selected_server = app.gateway_client_settings.servers[0].clone();
    let selected_key = crate::app::message::gateway_health::server_health_key(&selected_server)
        .expect("selected server has a health key");
    let other_key = "http://other.example:42617/v1/health".to_string();

    assert!(selected_gateway_became_healthy(
        &app.gateway_client_settings,
        &[(selected_key.clone(), true)],
    ));
    assert!(!selected_gateway_became_healthy(&app.gateway_client_settings, &[(other_key, true)],));

    app.gateway_client_settings.health.insert(selected_key.clone(), false);
    assert!(selected_gateway_became_healthy(
        &app.gateway_client_settings,
        &[(selected_key.clone(), true)],
    ));

    app.gateway_client_settings.health.insert(selected_key.clone(), true);
    assert!(!selected_gateway_became_healthy(
        &app.gateway_client_settings,
        &[(selected_key, true)],
    ));
}

#[test]
fn copy_code_records_content_hash_without_executing_clipboard_task() {
    use std::hash::{Hash, Hasher};

    let mut app = test_app();
    let content = "copy me";
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    content.hash(&mut hasher);
    let expected_hash = hasher.finish();

    let _clipboard_task = app.update(Message::CopyCode(content.to_string()));

    assert_eq!(app.clipboard_state.last_copied_code_hash, Some(expected_hash));
    assert!(app.clipboard_state.last_copy_time.is_some());
}

#[test]
fn copy_file_missing_path_preserves_clipboard_feedback() {
    let mut app = test_app();
    app.clipboard_state.last_copied_code_hash = Some(42);
    let missing_path =
        std::env::temp_dir().join(format!("vibe-window-missing-copy-file-{}", std::process::id()));
    let _ = app.update(Message::CopyFile(missing_path.to_string_lossy().into_owned()));
    assert_eq!(app.clipboard_state.last_copied_code_hash, Some(42));
}

#[test]
fn copy_feedback_expiration_only_clears_matching_hash_and_close_error_clears_message() {
    let mut app = test_app();
    app.clipboard_state.last_copied_code_hash = Some(11);
    app.clipboard_state.last_copy_time = Some(web_time::SystemTime::now());

    let _ = app.update(Message::CopyFeedbackExpired(11));
    assert_eq!(app.clipboard_state.last_copied_code_hash, Some(11));

    app.clipboard_state.last_copy_time =
        Some(web_time::SystemTime::now() - super::COPY_FEEDBACK_DURATION);
    let _ = app.update(Message::CopyFeedbackExpired(12));
    assert_eq!(app.clipboard_state.last_copied_code_hash, Some(11));
    assert!(app.clipboard_state.last_copy_time.is_some());

    let _ = app.update(Message::CopyFeedbackExpired(11));
    assert_eq!(app.clipboard_state.last_copied_code_hash, None);
    assert_eq!(app.clipboard_state.last_copy_time, None);

    app.input_feedback.error_message = Some("boom".to_string());
    let _ = app.update(Message::CloseError);
    assert_eq!(app.input_feedback.error_message, None);
}

#[test]
fn batch_message_applies_each_nested_update_in_order() {
    let mut app = test_app();
    app.input_feedback.error_message = Some("boom".to_string());
    app.clipboard_state.last_copied_code_hash = Some(99);
    app.clipboard_state.last_copy_time =
        Some(web_time::SystemTime::now() - super::COPY_FEEDBACK_DURATION);

    let _ = app.update(Message::Batch(vec![
        Message::BootstrapAcpAgentsLoaded(Ok(vec![
            "zeta".to_string(),
            "codex".to_string(),
            "alpha".to_string(),
        ])),
        Message::CopyFeedbackExpired(99),
        Message::CloseError,
        Message::None,
    ]));

    assert_eq!(app.session_state.acp_agents, ["codex", "alpha", "zeta"]);
    assert_eq!(app.clipboard_state.last_copied_code_hash, None);
    assert_eq!(app.clipboard_state.last_copy_time, None);
    assert_eq!(app.input_feedback.error_message, None);
}

#[test]
fn app_update_bootstrap_restores_source_without_overwriting_user_selection() {
    use crate::app::message::ViewMessage;
    use desktop_release::UpdateSource;
    let mut app = test_app();
    app.apply_bootstrap_app_config(json!({"app_update_source":"github"}));
    assert_eq!(app.desktop_update.source, Some(UpdateSource::Github));
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::AppUpdateSourceSelected(UpdateSource::Shiju),
    );
    app.apply_bootstrap_app_config(json!({"app_update_source":"github"}));
    assert_eq!(app.desktop_update.source, Some(UpdateSource::Shiju));
}

#[test]
fn app_update_late_bootstrap_preserves_checked_release() {
    use desktop_release::{DesktopRelease, UpdateSource};
    let mut app = test_app();
    app.desktop_update.source = Some(UpdateSource::Github);
    let release =
        DesktopRelease { source: UpdateSource::Github, version: "99.0.0".into(), assets: vec![] };
    app.desktop_update.release = Some(release.clone());
    app.apply_bootstrap_app_config(json!({}));
    assert_eq!(app.desktop_update.release, Some(release));
    assert_eq!(app.desktop_update.source, Some(UpdateSource::Github));
}

#[test]
fn bootstrap_reasoning_effort_restores_open_history_and_preserves_local_default_selection() {
    use vw_api_chat_identity::ReasoningEffortDto;

    let mut app = test_app();
    app.session_state.session_reasoning_efforts.clear();
    app.prepare_historical_session_model("history");
    app.session_state.active_session_id = Some("history".to_string());
    app.apply_bootstrap_app_config(json!({
        "session_reasoning_efforts": {"history": "xhigh"}
    }));
    assert_eq!(app.current_session_runtime().reasoning_effort, Some(ReasoningEffortDto::Xhigh));
    assert_eq!(app.session_state.reasoning_effort, Some(ReasoningEffortDto::Xhigh));

    app.session_state.session_reasoning_efforts.insert("history".to_string(), None);
    app.get_session_runtime_mut("history").reasoning_effort = None;
    app.apply_bootstrap_app_config(json!({
        "session_reasoning_efforts": {"history": "high", "other": "max"}
    }));
    assert_eq!(app.current_session_runtime().reasoning_effort, None);
    assert_eq!(app.session_state.reasoning_effort, None);
    assert_eq!(app.get_session_runtime("other").reasoning_effort, Some(ReasoningEffortDto::Max));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_startup_rejects_an_old_snapshot_after_switching_tenants_and_back() {
    use crate::app::impls::StartupGatewaySnapshot;
    use crate::app::message::{SettingsMessage, settings::GatewayClientMessage};
    use iced_runtime::task::into_stream;

    crate::app::config::with_settings_gateway(|_, _| {
        let mut app = test_app();
        let original = crate::app::config::load_gateway_client_config();
        let original_company = app.gateway_client_settings.company_id_input.clone();
        assert!(into_stream(app.update(Message::StartupCliServiceBootstrapped(Ok(())))).is_some());
        for company in ["100000001".to_string(), original_company] {
            let _ = app.update(Message::Settings(Box::new(SettingsMessage::GatewayClient(
                GatewayClientMessage::CompanyIdChanged(company),
            ))));
            let _ = app.update(Message::Settings(Box::new(SettingsMessage::GatewayClient(
                GatewayClientMessage::Save,
            ))));
        }
        let stale = StartupGatewaySnapshot {
            preferences: Some(Ok(json!({"model": "stale"}))),
            system: None,
            agent: None,
            catalog: None,
            tools: None,
            external_apps: None,
        };
        let _ = app.update(Message::StartupGatewaySnapshotLoaded(1, Box::new(stale)));
        assert!(app.session_state.model.is_empty());
        assert!(
            into_stream(
                app.startup_configuration.load(crate::app::config::gateway_client_endpoint()).map(
                    |(generation, snapshot)| Message::StartupGatewaySnapshotLoaded(
                        generation, snapshot
                    )
                )
            )
            .is_some()
        );
        crate::app::config::update_gateway_client_config(|config| *config = original).unwrap();
    });
}

#[test]
fn startup_model_backfills_an_open_project_until_the_project_has_its_own_choice() {
    let mut app = test_app();
    app.navigation_tabs.project_path = Some("/workspace/project".into());
    let _ = app.reload_project_chat_preferences(true);
    let _ = app.update(Message::StartupAppConfigLoaded(Ok(Box::new(json!({"model": "restored"})))));
    assert_eq!(app.session_state.model, "restored");

    app.invalidate_project_chat_preferences_read();
    app.apply_project_chat_preferences("local".into(), None);
    let _ = app.update(Message::StartupAppConfigLoaded(Ok(Box::new(json!({"model": "older"})))));
    assert_eq!(app.session_state.model, "local");
}

#[test]
fn startup_chat_defaults_preserve_an_unsubmitted_home_selection() {
    let mut app = test_app();
    app.invalidate_project_chat_preferences_read();
    app.apply_project_chat_preferences("local".into(), Some("local-agent".into()));

    let _ = app.update(Message::StartupAppConfigLoaded(Ok(Box::new(json!({
        "model": "remote",
        "acp_agent": "remote-agent",
    })))));

    assert_eq!(app.session_state.model, "local");
    assert_eq!(app.session_state.acp_agent.as_deref(), Some("local-agent"));
}

#[test]
fn input_model_provider_collapse_restores_and_preserves_local_edits() {
    use crate::app::message::ViewMessage;

    let mut app = test_app();
    let _ = app.update(Message::StartupAppConfigLoaded(Ok(Box::new(json!({
        "input_model_collapsed_provider_ids": ["openai", "custom"]
    })))));
    assert!(app.model_settings.input_collapsed_provider_ids.contains("openai"));
    assert!(app.model_settings.input_collapsed_provider_ids.contains("custom"));
    assert!(app.model_settings.expanded_provider_ids.is_empty());

    let _ = app.update(Message::View(Box::new(ViewMessage::ToggleInputModelProvider("openai".into()))));
    let _ = app.update(Message::View(Box::new(ViewMessage::ToggleInputModelProvider("anthropic".into()))));
    let expected = app.model_settings.input_collapsed_provider_ids.clone();
    assert!(!expected.contains("openai"));
    assert!(expected.contains("anthropic"));
    let _ = app.update(Message::View(Box::new(ViewMessage::CloseModelPopover)));
    let _ = app.update(Message::View(Box::new(ViewMessage::ToggleModelPopover)));
    let _ = app.update(Message::BootstrapAppConfig(Ok(Box::new(json!({
        "input_model_collapsed_provider_ids": ["openai"]
    })))));
    assert_eq!(app.model_settings.input_collapsed_provider_ids, expected);
}

#[test]
fn wrap_for_window_only_wraps_window_scoped_messages_and_splits_batches() {
    use crate::app::message::{ChatMessage, EditorMessage, ProjectMessage, TaskBoardMessage, ViewMessage};
    use crate::app::state::window_state::MainWindowState;
    use iced_runtime::task::into_stream;

    let win_a = iced::window::Id::unique();
    let win_b = iced::window::Id::unique();

    // 1. Global / process-shared messages pass through unwrapped
    assert!(!matches!(
        wrap_for_window(win_b, Message::Chat(Box::new(ChatMessage::AgentStreamDelta(1, "delta".into())))),
        Message::ForWindow(..)
    ));
    assert!(!matches!(
        wrap_for_window(win_b, Message::Chat(Box::new(ChatMessage::QuestionPollTick))),
        Message::ForWindow(..)
    ));
    assert!(!matches!(
        wrap_for_window(win_b, Message::Chat(Box::new(ChatMessage::PermissionPollTick))),
        Message::ForWindow(..)
    ));
    assert!(!matches!(
        wrap_for_window(win_b, Message::Chat(Box::new(ChatMessage::TodoPollTick))),
        Message::ForWindow(..)
    ));
    assert!(!matches!(
        wrap_for_window(win_b, Message::Chat(Box::new(ChatMessage::McpAppPanelTick))),
        Message::ForWindow(..)
    ));
    assert!(!matches!(
        wrap_for_window(win_b, Message::TaskBoard(Box::new(TaskBoardMessage::ContextMenuClosed))),
        Message::ForWindow(..)
    ));
    assert!(!matches!(
        wrap_for_window(win_b, Message::View(Box::new(ViewMessage::WindowFocused(win_b)))),
        Message::ForWindow(..)
    ));
    assert!(!matches!(
        wrap_for_window(win_b, Message::View(Box::new(ViewMessage::CreateProjectTaskShortcut(win_b)))),
        Message::ForWindow(..)
    ));
    assert!(!matches!(
        wrap_for_window(win_b, Message::View(Box::new(ViewMessage::TraverseFormFocus(win_b, false)))),
        Message::ForWindow(..)
    ));
    assert!(!matches!(
        wrap_for_window(
            win_b,
            Message::View(Box::new(ViewMessage::NavigateHistory(
                crate::app::page_history::HistoryDirection::Back,
                Some(win_b),
            ))),
        ),
        Message::ForWindow(..)
    ));
    #[cfg(not(target_arch = "wasm32"))]
    {
        assert!(!matches!(
            wrap_for_window(win_b, Message::Voice(Box::new(crate::app::message::voice::Event::ChatInterrupt))),
            Message::ForWindow(..)
        ));
        assert!(!matches!(
            wrap_for_window(
                win_b,
                Message::WorkbenchProjects(Box::new(
                    crate::app::workbench_projects::Event::CatalogLoaded(
                        1,
                        "scope".into(),
                        false,
                        Ok(Vec::new()),
                    ),
                )),
            ),
            Message::ForWindow(..)
        ));
    }

    // 2. Window-scoped messages are wrapped with ForWindow(win_b, ...)
    assert!(matches!(
        wrap_for_window(win_b, Message::Project(Box::new(ProjectMessage::FileTreeDragCancel))),
        Message::ForWindow(id, inner)
            if id == win_b && matches!(inner.as_ref(), Message::Project(__inner) if matches!(__inner.as_ref(), ProjectMessage::FileTreeDragCancel))
    ));
    assert!(matches!(
        wrap_for_window(win_b, Message::Editor(Box::new(EditorMessage::CloseSearch))),
        Message::ForWindow(id, inner)
            if id == win_b && matches!(inner.as_ref(), Message::Editor(__inner) if matches!(__inner.as_ref(), EditorMessage::CloseSearch))
    ));
    assert!(matches!(
        wrap_for_window(win_b, Message::View(Box::new(ViewMessage::ToggleModelPopover))),
        Message::ForWindow(id, inner)
            if id == win_b && matches!(inner.as_ref(), Message::View(__inner) if matches!(__inner.as_ref(), ViewMessage::ToggleModelPopover))
    ));
    assert!(matches!(
        wrap_for_window(win_b, Message::Chat(Box::new(ChatMessage::InputChanged("hello".into())))),
        Message::ForWindow(id, inner)
            if id == win_b && matches!(inner.as_ref(), Message::Chat(__inner) if matches!(__inner.as_ref(), ChatMessage::InputChanged(_)))
    ));
    assert!(matches!(
        wrap_for_window(win_b, Message::CopyShortcut),
        Message::ForWindow(id, inner) if id == win_b && matches!(*inner, Message::CopyShortcut)
    ));
    #[cfg(not(target_arch = "wasm32"))]
    assert!(matches!(
        wrap_for_window(
            win_b,
            Message::WorkbenchProjects(Box::new(
                crate::app::workbench_projects::Event::WorkspacePickerChanged(true),
            )),
        ),
        Message::ForWindow(id, inner)
            if id == win_b
                && matches!(
                    inner.as_ref(),
                    Message::WorkbenchProjects(__inner)
                 if matches!(__inner.as_ref(), crate::app::workbench_projects::Event::WorkspacePickerChanged(true),))
    ));

    // 3. Message::Batch is split and mapped item-by-item rather than wrapped as one ForWindow
    let wrapped_batch = wrap_for_window(
        win_b,
        Message::Batch(vec![
            Message::TaskBoard(Box::new(TaskBoardMessage::ContextMenuClosed)),
            Message::Editor(Box::new(EditorMessage::CloseSearch)),
            Message::Chat(Box::new(ChatMessage::AgentStreamDelta(2, "chunk".into()))),
        ]),
    );
    match wrapped_batch {
        Message::Batch(items) => {
            assert_eq!(items.len(), 3);
            assert!(matches!(&items[0], Message::TaskBoard(__inner) if matches!(__inner.as_ref(), TaskBoardMessage::ContextMenuClosed)));
            assert!(matches!(
                &items[1],
                Message::ForWindow(id, inner)
                    if *id == win_b && matches!(inner.as_ref(), Message::Editor(__inner) if matches!(__inner.as_ref(), EditorMessage::CloseSearch))
            ));
            assert!(matches!(
                &items[2],
                Message::Chat(__inner)
             if matches!(__inner.as_ref(), ChatMessage::AgentStreamDelta(2, _))));
        }
        other => panic!("expected split Message::Batch, got {other:?}"),
    }

    // 4. Background ForWindow update skips shared-state post-update side effects and keeps depth balanced
    let mut app = test_app();
    app.register_primary_window(win_a);
    app.insert_secondary_window(win_b, MainWindowState::default());
    app.navigation_tabs.screen = Screen::Home;
    app.model_settings.catalog_directory = Some("/stale-catalog".into());

    let bg_task = app.update(Message::ForWindow(
        win_b,
        Box::new(Message::Batch(vec![
            Message::ForWindow(win_b, Box::new(Message::View(Box::new(ViewMessage::CloseModelPopover)))),
            Message::View(Box::new(ViewMessage::CloseModelPopover)),
        ])),
    ));
    assert!(into_stream(bg_task).is_none());
    assert_eq!(app.main_windows.active_id(), Some(win_a));
    assert!(!app.main_windows.is_background_update());
    assert_eq!(app.navigation_tabs.screen, Screen::Home);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn idle_frame_preservation_ignores_configured_voice_endpoint_and_covers_stream_cli_and_idle_pointer() {
    use message::{
        ChatMessage, GeneralSettingsMessage, SettingsMessage, TaskBoardMessage, TerminalMessage,
        ViewMessage,
    };

    let mut app = test_app();
    let win = iced::window::Id::unique();
    app.register_primary_window(win);

    // Configuring a voice endpoint must NOT disable idle frame preservation.
    app.navigation_panels.show_system_settings = true;
    app.navigation_panels.system_settings_tab =
        crate::app::components::system_settings::SystemTab::Voice;
    let _ = crate::app::message::settings::voice::update(
        &mut app,
        crate::app::message::settings::voice::Event::Open,
    );
    assert!(app.voice.settings.has_endpoint());

    for message in [
        Message::Voice(Box::new(message::voice::Event::HotkeyTick)),
        #[cfg(any(unix, windows))]
        Message::Settings(Box::new(SettingsMessage::General(GeneralSettingsMessage::InstanceTick))),
        Message::Settings(Box::new(SettingsMessage::General(GeneralSettingsMessage::TrayTick))),
        Message::Chat(Box::new(ChatMessage::AgentStreamDelta(1, "chunk".into()))),
        Message::Chat(Box::new(ChatMessage::AgentStreamDeltaFlush("s1".into()))),
        Message::Chat(Box::new(ChatMessage::McpAppPanelTick)),
        Message::CliWorkbench(Box::new(crate::app::cli_workbench::Event::TerminalTick)),
        Message::GatewayHealthTick,
        Message::TaskBoard(Box::new(TaskBoardMessage::UiTick)),
        Message::Terminal(Box::new(TerminalMessage::CheckpointWorkspace)),
        Message::View(Box::new(ViewMessage::PointerMoved(32.0, 64.0))),
        Message::ForWindow(win, Box::new(Message::View(Box::new(ViewMessage::PointerMoved(32.0, 64.0))))),
    ] {
        assert!(
            app.can_preserve_idle_frame(&message),
            "expected idle frame preservation for {message:?}"
        );
    }

    // Idle PointerMoved updates cursor_position without scheduling any redraw.
    let _ = app.main_windows.take_redraw_requests();
    let task = app.update(Message::View(Box::new(ViewMessage::PointerMoved(88.0, 99.0))));
    assert_eq!(task.units(), 0);
    assert_eq!(app.cursor_position, iced::Point::new(88.0, 99.0));
    assert!(app.main_windows.take_redraw_requests().is_empty());

    // Once dragging starts, PointerMoved is no longer an idle frame-preserving event.
    app.layout_drag.dragging_settings = true;
    assert!(!app.can_preserve_idle_frame(&Message::View(Box::new(ViewMessage::PointerMoved(90.0, 99.0)))));
}

#[test]
fn copy_file_loaded_updates_or_preserves_clipboard_state() {
    let mut app = test_app();
    app.clipboard_state.last_copied_code_hash = Some(77);

    let _ = app.update(Message::CopyFileLoaded(Err(())));
    assert_eq!(app.clipboard_state.last_copied_code_hash, Some(77));

    let _ = app.update(Message::CopyFileLoaded(Ok("copied file body".into())));
    assert_ne!(app.clipboard_state.last_copied_code_hash, Some(77));
    assert!(app.clipboard_state.last_copied_code_hash.is_some());
}
