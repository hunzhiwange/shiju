#[test]
fn app_view_status_tests_module_is_wired() {
    assert!(module_path!().ends_with("app_view_status_tests"));
}

#[cfg(not(target_arch = "wasm32"))]
use crate::app::preview::{LspProgress, PreviewTab};
#[cfg(not(target_arch = "wasm32"))]
use crate::app::{Message, message::NotificationMessage};
#[cfg(not(target_arch = "wasm32"))]
use iced::advanced::renderer::Headless;
#[cfg(not(target_arch = "wasm32"))]
use iced::advanced::{Layout, Shell, clipboard, layout, mouse, widget::Tree};
#[cfg(not(target_arch = "wasm32"))]
use iced::{Event, Font, Pixels, Rectangle, Size};

#[cfg(not(target_arch = "wasm32"))]
fn preview_tab(path: &str, server_key: Option<&'static str>) -> PreviewTab {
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
        lsp_server_key: server_key,
        lsp_uri: Some("file:///workspace/src/main.rs".to_string()),
        lsp_language_id: Some("rust".to_string()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn status_bar_builds_ready_when_no_preview_tab_is_active() {
    let (mut app, _) = crate::app::App::new();
    std::hint::black_box(super::status_bar(&app));

    app.preview_state.lsp_status = Some("LSP: starting".to_string());
    std::hint::black_box(super::status_bar(&app));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn status_bar_builds_ready_and_global_status_for_tab_without_server_key() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.active_preview_path = Some("/workspace/src/main.rs".to_string());
    app.navigation_tabs.preview_tabs.push(preview_tab("/workspace/src/main.rs", None));

    std::hint::black_box(super::status_bar(&app));

    app.preview_state.lsp_status = Some("LSP: discovering server".to_string());
    std::hint::black_box(super::status_bar(&app));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn status_bar_builds_ready_when_active_path_has_no_matching_tab() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.active_preview_path = Some("/workspace/src/missing.rs".to_string());
    app.navigation_tabs
        .preview_tabs
        .push(preview_tab("/workspace/src/main.rs", Some("rust-analyzer")));
    app.preview_state.lsp_status = Some("LSP: starting".to_string());

    std::hint::black_box(super::status_bar(&app));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn status_bar_builds_active_tab_lsp_variants() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.active_preview_path = Some("/workspace/src/main.rs".to_string());
    app.navigation_tabs
        .preview_tabs
        .push(preview_tab("/workspace/src/main.rs", Some("rust-analyzer")));

    std::hint::black_box(super::status_bar(&app));

    app.preview_state.lsp_progress.insert(
        "rust-analyzer".to_string(),
        std::collections::HashMap::from([(
            "token".to_string(),
            LspProgress {
                title: "index".to_string(),
                message: Some("crates".to_string()),
                percentage: Some(42),
            },
        )]),
    );
    app.spinner_frame = 99;
    std::hint::black_box(super::status_bar(&app));

    app.preview_state
        .lsp_progress
        .get_mut("rust-analyzer")
        .unwrap()
        .get_mut("token")
        .unwrap()
        .percentage = Some(100);
    std::hint::black_box(super::status_bar(&app));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn status_bar_builds_global_status_when_server_has_no_progress_map() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.active_preview_path = Some("/workspace/src/main.rs".to_string());
    app.navigation_tabs
        .preview_tabs
        .push(preview_tab("/workspace/src/main.rs", Some("rust-analyzer")));
    app.preview_state.lsp_status = Some("LSP: initializing".to_string());

    std::hint::black_box(super::status_bar(&app));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn status_bar_builds_server_key_when_progress_map_is_empty() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.active_preview_path = Some("/workspace/src/main.rs".to_string());
    app.navigation_tabs
        .preview_tabs
        .push(preview_tab("/workspace/src/main.rs", Some("rust-analyzer")));
    app.preview_state
        .lsp_progress
        .insert("rust-analyzer".to_string(), std::collections::HashMap::new());

    std::hint::black_box(super::status_bar(&app));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn status_bar_builds_running_progress_with_missing_optional_fields() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.active_preview_path = Some("/workspace/src/main.rs".to_string());
    app.navigation_tabs
        .preview_tabs
        .push(preview_tab("/workspace/src/main.rs", Some("rust-analyzer")));
    app.preview_state.lsp_progress.insert(
        "rust-analyzer".to_string(),
        std::collections::HashMap::from([(
            "token".to_string(),
            LspProgress { title: "index".to_string(), message: None, percentage: None },
        )]),
    );

    std::hint::black_box(super::status_bar(&app));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn status_bar_builds_overcomplete_progress_as_completion() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.active_preview_path = Some("/workspace/src/main.rs".to_string());
    app.navigation_tabs
        .preview_tabs
        .push(preview_tab("/workspace/src/main.rs", Some("rust-analyzer")));
    app.preview_state.lsp_progress.insert(
        "rust-analyzer".to_string(),
        std::collections::HashMap::from([(
            "token".to_string(),
            LspProgress {
                title: "index".to_string(),
                message: Some("done".to_string()),
                percentage: Some(125),
            },
        )]),
    );

    std::hint::black_box(super::status_bar(&app));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn status_bar_builds_notification_variant() {
    let (mut app, _) = crate::app::App::new();
    app.notification_state.notifications.push(crate::app::state::Notification {
        localized_message: None,
        id: 1,
        message: "warning".to_string(),
        created_at: web_time::SystemTime::UNIX_EPOCH,
    });

    std::hint::black_box(super::status_bar(&app));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn status_bar_builds_multiple_notification_count() {
    let (mut app, _) = crate::app::App::new();
    for id in 1..=3 {
        app.notification_state.notifications.push(crate::app::state::Notification {
            localized_message: None,
            id,
            message: format!("warning {id}"),
            created_at: web_time::SystemTime::UNIX_EPOCH,
        });
    }

    std::hint::black_box(super::status_bar(&app));
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn status_bar_uses_reserved_height() {
    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let (app, _) = crate::app::App::new();
    let mut status_bar = super::status_bar(&app);
    let limits = layout::Limits::new(Size::ZERO, Size::new(800.0, 80.0));
    let mut tree = Tree::new(status_bar.as_widget());
    let node = status_bar.as_widget_mut().layout(&mut tree, &renderer, &limits);

    assert_eq!(node.bounds().height, super::STATUS_BAR_HEIGHT);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn status_bar_exposes_terminal_beside_notification() {
    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let (mut app, _) = crate::app::App::new();
    app.terminal.set_visible(false);
    let mut status_bar = super::status_bar(&app);
    let limits = layout::Limits::new(Size::ZERO, Size::new(800.0, 40.0));
    let mut tree = Tree::new(status_bar.as_widget());
    let node = status_bar.as_widget_mut().layout(&mut tree, &renderer, &limits);
    let row =
        Layout::new(&node).children().next().expect("status bar container should contain a row");
    let children: Vec<_> = row.children().collect();
    let notification = children.last().expect("notification should remain at the trailing edge");
    let terminal = &children[children.len() - 2];
    let mut click = |bounds: Rectangle| {
        let cursor = mouse::Cursor::Available(bounds.center());
        let mut clipboard = clipboard::Null;
        let mut messages = Vec::new();

        for event in [
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ] {
            let mut shell = Shell::new(&mut messages);
            status_bar.as_widget_mut().update(
                &mut tree,
                &event,
                Layout::new(&node),
                cursor,
                &renderer,
                &mut clipboard,
                &mut shell,
                &Rectangle::INFINITE,
            );
        }
        messages
    };

    assert!(click(notification.bounds()).into_iter().any(|message| {
        matches!(message, Message::Notification(__inner) if matches!(__inner.as_ref(), NotificationMessage::ToggleExpanded))
    }));
    assert!(click(terminal.bounds()).into_iter().any(|message| {
        matches!(message, Message::View(__inner) if matches!(__inner.as_ref(), crate::app::message::ViewMessage::ToggleTerminalPanel))
    }));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn project_terminal_docks_and_toggles_without_changing_the_active_page() {
    use crate::app::config::desktop_test_gateway::{set_gateway_port, temp_home};
    use crate::app::{Screen, message::TerminalMessage, project_switcher};

    let (_lock, _home, _environment) = temp_home();
    set_gateway_port(1);
    let (mut app, _) = crate::app::App::new();
    app.terminal.set_visible(false);

    for screen in [Screen::Projects, Screen::GitWorkbench] {
        app.navigation_tabs.screen = screen;
        let tabs = app.navigation_tabs.open_tabs.len();
        let active_tab = app.navigation_tabs.active_tab_id.clone();

        let show = project_switcher::terminal_entry_message(&app);
        let _ = app.update(show);
        assert!(app.terminal.is_visible);
        assert!(!app.terminal.is_fullscreen);
        assert!(app.terminal.height > 0.0);

        let _ = app.update(Message::Terminal(Box::new(TerminalMessage::ToggleFullscreen)));
        assert!(app.terminal.is_fullscreen);
        let _ = app.update(Message::Terminal(Box::new(TerminalMessage::ToggleFullscreen)));
        assert!(!app.terminal.is_fullscreen);

        let hide = project_switcher::terminal_entry_message(&app);
        let _ = app.update(hide);
        assert!(!app.terminal.is_visible);
        assert_eq!(app.navigation_tabs.screen, screen);
        assert_eq!(app.navigation_tabs.active_tab_id, active_tab);
        assert_eq!(app.navigation_tabs.open_tabs.len(), tabs);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn project_terminal_returns_to_current_chat_and_only_highlights_its_terminal() {
    use crate::app::config::desktop_test_gateway::{set_gateway_port, temp_home};
    use crate::app::{Screen, message::ViewMessage, project_switcher};

    let (_lock, home, _environment) = temp_home();
    set_gateway_port(1);
    let current = tempfile::tempdir_in(home.path()).unwrap();
    let other = tempfile::tempdir_in(home.path()).unwrap();
    let current_path = current.path().to_str().unwrap();
    let other_path = other.path().to_str().unwrap();
    let (mut app, _) = crate::app::App::new();
    app.terminal.set_visible(false);
    let _ = app.open_project(current_path.to_owned());
    let current_tab = app.navigation_tabs.active_tab_id.clone();
    app.session_state.active_session_id = Some("current-chat".into());

    app.select_terminal_project(other_path.to_owned());
    app.terminal.set_visible(true);
    assert_eq!(app.terminal_project_path(), Some(other_path));
    assert!(!project_switcher::project_terminal_active(&app));

    let _ = app.update(Message::View(Box::new(ViewMessage::OpenProjects)));
    assert_eq!(app.navigation_tabs.screen, Screen::Projects);
    assert!(!project_switcher::project_terminal_active(&app));
    let open = project_switcher::terminal_entry_message(&app);
    let _ = app.update(open);

    assert_eq!(app.navigation_tabs.screen, Screen::Project);
    assert_eq!(app.navigation_tabs.active_tab_id, current_tab);
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("current-chat"));
    assert_eq!(app.terminal_project_path(), Some(current_path));
    assert!(project_switcher::project_terminal_active(&app));

    app.terminal.set_fullscreen(true);
    assert!(!project_switcher::project_terminal_active(&app));
    let open = project_switcher::terminal_entry_message(&app);
    let _ = app.update(open);
    assert!(project_switcher::project_terminal_active(&app));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn status_bar_builds_account_entry_and_open_menu() {
    let (mut app, _) = crate::app::App::new();
    std::hint::black_box(super::status_bar(&app));
    app.account.menu_open = true;
    std::hint::black_box(super::status_bar(&app));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn status_bar_adapts_to_dark_light_and_reduced_transparency_glass_tokens() {
    use config_ui::VisualQualityMode;
    use desktop_ui_controls::glass::resolve_glass_tokens;
    use iced::Theme;

    let (mut app, _) = crate::app::App::new();
    for theme in [Theme::Dark, Theme::Light] {
        for mode in [
            VisualQualityMode::Ultra,
            VisualQualityMode::Balanced,
            VisualQualityMode::ReducedTransparency,
        ] {
            app.appearance.glass_tokens = resolve_glass_tokens(&theme, None, mode, false, false);
            std::hint::black_box(super::status_bar(&app));
        }
    }
}
