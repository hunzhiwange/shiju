use std::sync::Arc;

use super::{AgentRequest, App, Message, message};
use crate::app::models::{ChatMessage as ChatModelMessage, ChatRole};
use crate::app::state::AcpHistoryReplayMode;

fn guardrail_app() -> App {
    App::new().0
}

fn chat_msg(role: ChatRole, content: &str) -> ChatModelMessage {
    ChatModelMessage {
        role,
        content: content.to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    }
}

fn guardrail_agent_request(id: u64, session_id: &str) -> Arc<AgentRequest> {
    Arc::new(AgentRequest {
        collaboration: None,
        knowledge: None,
        media_model: None,
        id,
        session: session_id.to_string(),
        query: "guardrail query".to_string(),
        root: None,
        model: None,
        reasoning_effort: None,
        acp_test: false,
        acp_model_source: Default::default(),
        acp_native_selection: None,
        acp_agent: None,
        acp_allowed_tools: None,
        agent: None,
        allowed_tools: None,
        require_agent_tool: false,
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
fn app_perf_guardrails_message_enum_size_within_64_bytes() {
    let size = std::mem::size_of::<Message>();
    assert!(size <= 64, "vw_desktop::app::Message size must stay <= 64 bytes, got {size} bytes");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn app_perf_guardrails_idle_frame_preservation_and_zero_redraw_with_voice_endpoint() {
    use message::{ChatMessage, GeneralSettingsMessage, SettingsMessage, ViewMessage};

    let _process_lock =
        crate::app::TEST_PROCESS_STATE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    let mut app = guardrail_app();
    let win = iced::window::Id::unique();
    app.register_primary_window(win);

    // Configure a voice endpoint while keeping voice capture/draft/recordings idle.
    app.navigation_panels.show_system_settings = true;
    app.navigation_panels.system_settings_tab =
        crate::app::components::system_settings::SystemTab::Voice;
    let _ = crate::app::message::settings::voice::update(
        &mut app,
        crate::app::message::settings::voice::Event::Open,
    );
    assert!(
        app.voice.settings.has_endpoint(),
        "voice endpoint must be configured before idle frame assertions"
    );

    // Prime an active stream so subsequent AgentStreamDelta events enter the buffered state.
    let session_id = "perf-idle-stream".to_string();
    let request_id = 707_u64;
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![chat_msg(ChatRole::User, "hello"), chat_msg(ChatRole::Assistant, "")];
    app.chat_view.chat_message_ids = vec![None, None];
    {
        let runtime = app.get_session_runtime_mut(&session_id);
        runtime.request_lifecycle.active_agent_request =
            Some(guardrail_agent_request(request_id, &session_id));
        runtime.request_lifecycle.is_requesting = true;
    }
    let _ = app
        .update(Message::Chat(Box::new(ChatMessage::AgentStreamDelta(request_id, "seed".into()))));
    let _ = app.update(Message::Chat(Box::new(ChatMessage::AgentStreamDelta(
        request_id,
        "scheduled".into(),
    ))));
    let _ = app.main_windows.take_redraw_requests();

    let idle_messages = [
        Message::Voice(Box::new(message::voice::Event::HotkeyTick)),
        #[cfg(any(unix, windows))]
        Message::Settings(Box::new(SettingsMessage::General(GeneralSettingsMessage::InstanceTick))),
        Message::Settings(Box::new(SettingsMessage::General(GeneralSettingsMessage::TrayTick))),
        Message::Chat(Box::new(ChatMessage::AgentStreamDelta(
            request_id,
            " buffered-chunk".into(),
        ))),
        Message::CliWorkbench(Box::new(crate::app::cli_workbench::Event::TerminalTick)),
        Message::View(Box::new(ViewMessage::PointerMoved(120.0, 240.0))),
        Message::ForWindow(
            win,
            Box::new(Message::View(Box::new(ViewMessage::PointerMoved(128.0, 256.0)))),
        ),
    ];

    for msg in idle_messages {
        assert!(
            app.can_preserve_idle_frame(&msg),
            "configured voice endpoint must not break can_preserve_idle_frame for {msg:?}"
        );
        let task = app.update(msg);
        assert_eq!(task.units(), 0, "idle poll/buffered message must not schedule work");
        assert!(
            app.main_windows.take_redraw_requests().is_empty(),
            "idle poll/buffered message must not produce any redraw request"
        );
    }

    assert!(app.voice.settings.has_endpoint());
    assert_eq!(app.cursor_position, iced::Point::new(128.0, 256.0));
    assert!(app.get_session_runtime(&session_id).pending_stream_delta.ends_with(" buffered-chunk"));
    assert!(!app.can_preserve_idle_frame(&Message::AmbientGlowTick));

    // Once dragging starts, PointerMoved must stop preserving the idle frame and request redraw.
    app.layout_drag.dragging_settings = true;
    let drag_move = Message::View(Box::new(ViewMessage::PointerMoved(140.0, 260.0)));
    assert!(!app.can_preserve_idle_frame(&drag_move));
    let _ = app.update(drag_move);
    assert!(
        !app.main_windows.take_redraw_requests().is_empty(),
        "dragging PointerMoved must schedule a window redraw"
    );
}

#[test]
fn app_perf_guardrails_streaming_long_reply_hits_incremental_render_cache() {
    use crate::app::components::chat_panel::message_view::{
        build_render_cache_entry, hash_chat_content,
    };
    use message::ChatMessage;

    let mut app = guardrail_app();
    let session_id = "perf-long-stream".to_string();
    let request_id = 9_001_u64;
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat =
        vec![chat_msg(ChatRole::User, "请输出长篇分析"), chat_msg(ChatRole::Assistant, "")];
    app.chat_view.chat_message_ids = vec![None, None];
    app.chat_view.chat_render_cache.insert(
        0,
        build_render_cache_entry(
            "请输出长篇分析",
            "请输出长篇分析",
            hash_chat_content("请输出长篇分析"),
            false,
        ),
    );
    app.chat_view.chat_visible_text_cache = vec![Some("请输出长篇分析".into()), None];
    app.chat_view.chat_copy_hash_cache = vec![Some(hash_chat_content("请输出长篇分析")), None];
    {
        let runtime = app.get_session_runtime_mut(&session_id);
        runtime.request_lifecycle.active_agent_request =
            Some(guardrail_agent_request(request_id, &session_id));
        runtime.request_lifecycle.is_requesting = true;
    }

    let mut prev_stable_prefix = 0_usize;
    let body_line = "x".repeat(980);
    for round in 0..48_usize {
        let chunk = if round == 0 {
            format!("<think>plan</think>\n\nParagraph {round:02}: {body_line}\n\n")
        } else {
            format!("Paragraph {round:02}: {body_line}\n\n")
        };
        let _ =
            app.update(Message::Chat(Box::new(ChatMessage::AgentStreamDelta(request_id, chunk))));
        let _ = app.update(Message::Chat(Box::new(ChatMessage::AgentStreamDeltaFlush(
            session_id.clone(),
        ))));

        assert!(
            app.chat_view.chat_render_cache.contains_key(&0),
            "history message render cache entry must not be evicted during streaming"
        );
        let entry = app
            .chat_view
            .chat_render_cache
            .get(&1)
            .expect("finish_active_stream_tail_update must maintain incremental render cache");
        let streaming = entry
            .streaming
            .as_ref()
            .expect("streaming cache state must persist across flushes instead of full rebuild");
        assert_eq!(streaming.raw_len, app.chat_view.chat[1].content.len());
        assert!(
            streaming.stable_prefix_bytes >= prev_stable_prefix,
            "stable prefix must advance monotonically during long stream"
        );
        prev_stable_prefix = streaming.stable_prefix_bytes;
        assert_ne!(entry.content_hash, 0);
        assert_eq!(
            app.chat_view.chat_visible_text_cache[1].as_deref(),
            Some(streaming.visible_text.as_str())
        );
        assert_eq!(app.chat_view.chat_copy_hash_cache[1], entry.copy_content_hash);
    }

    assert!(app.chat_view.chat[1].content.len() > 32 * 1024);
    assert!(
        prev_stable_prefix > 0,
        "long streaming reply must advance stable_prefix_bytes past mutable tail window"
    );
    let final_entry = &app.chat_view.chat_render_cache[&1];
    assert!(final_entry.display_text.len() > 32 * 1024);
    assert!(final_entry.has_special_blocks);

    let work = app.get_session_runtime(&session_id).stream_render_state.work();
    assert_eq!(
        work.full_content_parses, 0,
        "streaming tail updates must avoid full content parses"
    );
    assert_eq!(
        work.full_content_hashes, 0,
        "streaming tail updates must avoid full content hashes"
    );
    assert!(work.tail_parses >= 48);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn app_perf_guardrails_multi_window_preserves_sidebar_cache_and_live_frame() {
    use super::Screen;
    use crate::app::WindowHost;
    use crate::app::state::{NativeStartupState, WorkspaceMode, window_state::MainWindowState};
    use iced::advanced::{clipboard, renderer::Headless};
    use iced::{Event, Font, Pixels, Renderer, Size, Theme, mouse, renderer, window};
    use iced_runtime::UserInterface;

    let mut app = guardrail_app();
    app.startup_state = NativeStartupState::Ready;
    let first = window::Id::unique();
    let second = window::Id::unique();
    app.register_window_ids(first, None);
    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/workspace/window-a".into());
    app.workspace_state.recent_projects =
        vec!["/workspace/window-a".into(), "/workspace/window-b".into()];

    let mut second_state = MainWindowState::for_new_window(&app);
    second_state.navigation_mode.workspace_mode = WorkspaceMode::Work;
    second_state.navigation_tabs.screen = Screen::Project;
    second_state.navigation_tabs.project_path = Some("/workspace/window-b".into());
    app.insert_secondary_window(second, second_state);

    drop(crate::app::views::project::view(&app));
    let first_sidebar = app
        .session_ui_projection
        .sidebar
        .borrow()
        .clone()
        .expect("primary window view should populate WorkSidebarModel cache");

    assert!(app.swap_in_window(second));
    assert!(app.session_ui_projection.sidebar.borrow().is_none());
    drop(crate::app::views::project::view(&app));
    let second_sidebar = app
        .session_ui_projection
        .sidebar
        .borrow()
        .clone()
        .expect("secondary window view should populate its own WorkSidebarModel cache");
    assert!(!Arc::ptr_eq(&first_sidebar, &second_sidebar));

    assert!(app.swap_in_window(first));
    let restored_first = app
        .session_ui_projection
        .sidebar
        .borrow()
        .clone()
        .expect("primary WorkSidebarModel cache must survive window switches");
    assert!(Arc::ptr_eq(&first_sidebar, &restored_first));

    assert!(app.swap_in_window(second));
    let restored_second = app
        .session_ui_projection
        .sidebar
        .borrow()
        .clone()
        .expect("secondary WorkSidebarModel cache must survive window switches");
    assert!(Arc::ptr_eq(&second_sidebar, &restored_second));

    assert!(app.swap_in_window(first));

    let mut headless = <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
        .await
        .expect("headless renderer");
    let host = WindowHost::new(app);
    let size = Size::new(1200.0, 800.0);
    let mut ui =
        UserInterface::build(host.view_window(second), size, Default::default(), &mut headless);
    let _ = ui.update(
        &[Event::Window(window::Event::RedrawRequested(iced::time::Instant::now()))],
        mouse::Cursor::Unavailable,
        &mut headless,
        &mut clipboard::Null,
        &mut Vec::new(),
    );
    ui.draw(
        &mut headless,
        &Theme::Dark,
        &renderer::Style { text_color: Theme::Dark.palette().text },
        mouse::Cursor::Unavailable,
    );
    assert!(host.has_live_frame(), "rendering secondary window must establish a live Frame");

    let title_first = host.title_for_window(first);
    let title_second = host.title_for_window(second);
    let theme_first = host.theme_for_window(first);
    let theme_second = host.theme_for_window(second);
    let _style_first = host.window_style(&theme_first);
    let _style_second = host.window_style(&theme_second);

    assert!(!title_first.is_empty());
    assert!(!title_second.is_empty());
    assert!(
        host.has_live_frame(),
        "reading window title/theme/style across windows must keep live Frame intact"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn app_perf_guardrails_macos_cjk_fonts_not_duplicated() {
    let loaded = desktop_assets::fonts::load_all();
    assert!(
        !loaded.iter().any(|font| font.as_ref() == desktop_assets::fonts::NOTO_SANS_CJK_SC_REGULAR),
        "macOS load_all must not duplicate 32MB NOTO_SANS_CJK_SC_REGULAR"
    );
    assert!(
        !loaded.iter().any(|font| font.as_ref() == desktop_assets::fonts::NOTO_SANS_CJK_SC_BOLD),
        "macOS load_all must not duplicate NOTO_SANS_CJK_SC_BOLD"
    );
    assert!(
        loaded.iter().any(|font| font.as_ref() == desktop_assets::fonts::JETBRAINS_MONO_REGULAR),
        "macOS load_all must retain JetBrains Mono Regular"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn app_perf_guardrails_workspace_release_profile_and_no_rav1e() {
    use std::path::Path;

    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root");
    let root_manifest_raw =
        std::fs::read_to_string(workspace_root.join("Cargo.toml")).expect("read root Cargo.toml");
    let root_manifest: toml::Value =
        toml::from_str(&root_manifest_raw).expect("parse root Cargo.toml");

    let release = root_manifest
        .get("profile")
        .and_then(|value| value.get("release"))
        .expect("[profile.release] must exist");
    assert_eq!(
        release.get("strip").and_then(toml::Value::as_str),
        Some("symbols"),
        "[profile.release] must set strip = \"symbols\""
    );
    assert_eq!(
        release.get("codegen-units").and_then(toml::Value::as_integer),
        Some(1),
        "[profile.release] must set codegen-units = 1"
    );
    assert_ne!(
        release.get("panic").and_then(toml::Value::as_str),
        Some("abort"),
        "[profile.release] must preserve unwind instead of panic = \"abort\""
    );

    let forbidden_image_features = ["avif", "avif-native", "rav1e", "exr"];
    let workspace_image = root_manifest
        .get("workspace")
        .and_then(|value| value.get("dependencies"))
        .and_then(|value| value.get("image"))
        .and_then(toml::Value::as_table)
        .expect("[workspace.dependencies.image] must be configured");
    assert_eq!(
        workspace_image.get("default-features").and_then(toml::Value::as_bool),
        Some(false),
        "[workspace.dependencies.image] must disable default-features"
    );
    let workspace_image_features = workspace_image
        .get("features")
        .and_then(toml::Value::as_array)
        .expect("[workspace.dependencies.image].features must be an array");
    for forbidden in forbidden_image_features {
        assert!(
            !workspace_image_features.iter().any(|feature| feature.as_str() == Some(forbidden)),
            "[workspace.dependencies.image] must not enable forbidden feature {forbidden}"
        );
    }

    let check_dep_table = |manifest_path: &Path, deps: &toml::Table| {
        assert!(
            !deps.contains_key("rav1e"),
            "{} must not depend directly on rav1e",
            manifest_path.display()
        );
        if let Some(image_dep) = deps.get("image") {
            let table = image_dep.as_table().unwrap_or_else(|| {
                panic!(
                    "{} must not use bare `image = \"...\"` with default features",
                    manifest_path.display()
                )
            });
            let uses_workspace =
                table.get("workspace").and_then(toml::Value::as_bool) == Some(true);
            let disables_default =
                table.get("default-features").and_then(toml::Value::as_bool) == Some(false);
            assert!(
                uses_workspace || disables_default,
                "{} image dependency must inherit workspace or set default-features = false",
                manifest_path.display()
            );
            if let Some(features) = table.get("features").and_then(toml::Value::as_array) {
                for forbidden in forbidden_image_features {
                    assert!(
                        !features.iter().any(|feature| feature.as_str() == Some(forbidden)),
                        "{} image dependency must not enable forbidden feature {forbidden}",
                        manifest_path.display()
                    );
                }
            }
        }
    };

    let members = root_manifest
        .get("workspace")
        .and_then(|value| value.get("members"))
        .and_then(toml::Value::as_array)
        .expect("[workspace].members must exist");
    for member in members {
        let member_rel = member.as_str().expect("workspace member string");
        let manifest_path = workspace_root.join(member_rel).join("Cargo.toml");
        let raw = std::fs::read_to_string(&manifest_path)
            .unwrap_or_else(|error| panic!("read {}: {error}", manifest_path.display()));
        let parsed: toml::Value = toml::from_str(&raw)
            .unwrap_or_else(|error| panic!("parse {}: {error}", manifest_path.display()));

        for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
            if let Some(deps) = parsed.get(section).and_then(toml::Value::as_table) {
                check_dep_table(&manifest_path, deps);
            }
        }
        if let Some(targets) = parsed.get("target").and_then(toml::Value::as_table) {
            for target_cfg in targets.values() {
                for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
                    if let Some(deps) = target_cfg.get(section).and_then(toml::Value::as_table) {
                        check_dep_table(&manifest_path, deps);
                    }
                }
            }
        }
    }
}
