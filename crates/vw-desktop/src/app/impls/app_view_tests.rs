use super::*;
use crate::app::state::WorkspaceMode;
use serde_json::Map;

fn test_app() -> App {
    App::new().0
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn main_window_uses_startup_transition_until_service_is_ready() {
    let mut app = test_app();
    let main_window = iced::window::Id::unique();

    assert_eq!(app.main_window_view_kind(), MainWindowViewKind::StartupTransition);
    std::hint::black_box(app.view_window(main_window));

    app.startup_state = crate::app::state::NativeStartupState::Ready;
    assert_eq!(app.main_window_view_kind(), MainWindowViewKind::MainInterface);
    std::hint::black_box(app.view_window(main_window));
}

#[test]
fn view_window_routes_task_pet_window_to_pet_view() {
    let mut app = test_app();
    let pet_window = iced::window::Id::unique();
    app.task_pet_window_id = Some(pet_window);

    let _pet: iced::Element<'_, Message> = app.view_window(pet_window);
    let _main: iced::Element<'_, Message> = app.view_window(iced::window::Id::unique());
}

#[test]
fn view_builds_for_primary_screens_without_modal_state() {
    let mut app = test_app();

    for screen in [
        Screen::Home,
        Screen::Project,
        Screen::Usage,
        Screen::Knowledge,
        Screen::WorkflowManager,
        Screen::TaskBoard,
        Screen::Cron,
        Screen::Projects,
        Screen::ShijuApps,
        Screen::ShijuSkills,
        Screen::ExpertHub,
    ] {
        app.navigation_tabs.screen = screen;
        let _element: iced::Element<'_, Message> = app.view();
    }
}

#[test]
fn view_builds_preview_screen() {
    let mut app = test_app();
    app.navigation_tabs.screen = Screen::Preview;

    std::hint::black_box(app.view());
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn dark_desktop_tools_keep_bright_wallpaper_out_of_gutters_and_status_bar() {
    use desktop_theme::theme_catalog::{
        ThemeStore, resolve_active_theme_skin, restore_bundled_preset, to_iced_theme,
    };
    use iced::advanced::renderer::{Headless, Style};
    use iced::{Font, Pixels, Size, mouse};
    use iced_runtime::UserInterface;

    let directory = tempfile::tempdir().expect("temporary theme directory");
    let preset = "mirror-lake-ribbon";
    restore_bundled_preset(directory.path(), preset).expect("bundled theme files");
    let store = ThemeStore::new(directory.path());
    let theme = to_iced_theme(&store.load(preset).expect("bundled theme")).expect("Iced theme");
    let skin = resolve_active_theme_skin(&store, preset).expect("bundled theme wallpaper");
    assert!(theme.extended_palette().is_dark);

    let mut renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("headless renderer");
    let mut app = test_app();
    app.main_window_id = Some(iced::window::Id::unique());
    app.appearance.app_theme = theme.clone();

    for width in [600, 1000] {
        let size = Size::new(width, 600);
        let mut render = |content: Element<'_, Message>| {
            let mut ui = UserInterface::build(
                content,
                Size::new(size.width as f32, size.height as f32),
                Default::default(),
                &mut renderer,
            );
            ui.draw(
                &mut renderer,
                &theme,
                &Style { text_color: theme.palette().text },
                mouse::Cursor::Unavailable,
            );
            renderer.screenshot(size, 1.0, theme.palette().background)
        };
        let gutter = (240 * width as usize + 4) * 4;
        let status = ((size.height as usize - 4) * width as usize + width as usize - 4) * 4;
        let wallpaper = desktop_navigation::view_layout::with_wallpaper(
            iced::widget::Space::new().width(iced::Length::Fill).height(iced::Length::Fill).into(),
            skin.background_path.as_ref(),
        );
        assert!(render(wallpaper)[gutter] > 200, "the bright wallpaper must render");

        for screen in [Screen::CliWorkbench, Screen::GitWorkbench, Screen::Preview, Screen::Usage] {
            app.navigation_tabs.screen = screen;
            app.appearance.active_theme_skin = Some(skin.clone());
            let with_wallpaper = render(app.view());
            app.appearance.active_theme_skin.as_mut().unwrap().background_path = None;
            let without_wallpaper = render(app.view());
            assert_eq!(
                &with_wallpaper[status..status + 4],
                &without_wallpaper[status..status + 4],
                "{screen:?} status bar at width {width}"
            );
            if matches!(screen, Screen::CliWorkbench | Screen::Usage) {
                assert_eq!(
                    &with_wallpaper[gutter..gutter + 4],
                    &without_wallpaper[gutter..gutter + 4],
                    "{screen:?} gutter at width {width}"
                );
            }
        }
    }
}

#[test]
fn view_builds_workflow_tool_screen() {
    let mut app = test_app();
    app.navigation_tabs.screen = Screen::WorkflowTool;

    std::hint::black_box(app.view());
}

#[test]
fn view_builds_with_settings_notifications_error_and_toast_overlays() {
    let mut app = test_app();
    app.navigation_panels.show_system_settings = true;
    app.notification_state.notifications_expanded = true;
    app.input_feedback.error_message = Some("failure".to_string());
    let _ = app.show_success_toast("saved");

    let _element: iced::Element<'_, Message> = app.view();
}

#[tokio::test(flavor = "multi_thread")]
async fn toast_show_replace_and_dismiss_preserve_acp_scroll_offsets_and_viewports() {
    use iced::advanced::renderer::Headless;
    use iced::advanced::widget::{Operation, Tree, operation};
    use iced::advanced::{Layout, layout};
    use iced::{Font, Pixels, Rectangle, Size, Vector};

    #[derive(Default)]
    struct ScrollPositions {
        seed: bool,
        positions: Vec<(Rectangle, Vector)>,
    }

    impl Operation for ScrollPositions {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }

        fn scrollable(
            &mut self,
            _id: Option<&iced::widget::Id>,
            bounds: Rectangle,
            content_bounds: Rectangle,
            translation: Vector,
            state: &mut dyn operation::Scrollable,
        ) {
            if content_bounds.height > bounds.height {
                if self.seed {
                    state.scroll_to(operation::scrollable::AbsoluteOffset {
                        x: None,
                        y: Some(200.0),
                    });
                }
                self.positions.push((bounds, translation));
            }
        }
    }

    let mut app = test_app();
    app.navigation_tabs.screen =
        Screen::AgentManagement(desktop_ui_controls::settings_navigation::AgentManagementPage::Acp);
    for agent in ["claude", "gemini", "opencode", "codex", "openclaw", "copilot"] {
        app.acp_settings.catalog.insert(agent.into(), Default::default());
    }
    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("headless renderer");
    let mut tree = Tree::empty();
    let mut expected = None;
    for (step, kind) in [
        None,
        Some(crate::app::state::ToastKind::Success),
        Some(crate::app::state::ToastKind::Error),
        None,
        Some(crate::app::state::ToastKind::Info),
        None,
        Some(crate::app::state::ToastKind::Warning),
        None,
    ]
    .into_iter()
    .enumerate()
    {
        app.toast_state.active_toast = kind.map(|kind| crate::app::state::Toast {
            id: step,
            kind,
            message: "连接测试结果".into(),
            localized_message: None,
        });
        let mut element = app.view();
        tree.diff(element.as_widget());
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(1200.0, 700.0)),
        );
        if step == 0 {
            let mut seed = ScrollPositions { seed: true, ..Default::default() };
            element.as_widget_mut().operate(&mut tree, Layout::new(&node), &renderer, &mut seed);
        }
        let mut observed = ScrollPositions::default();
        element.as_widget_mut().operate(&mut tree, Layout::new(&node), &renderer, &mut observed);
        assert!(
            observed.positions.iter().any(|(_, offset)| offset.y > 0.0),
            "ACP must stay scrolled while toast changes at step {step}"
        );
        if let Some(expected) = &expected {
            assert_eq!(
                &observed.positions, expected,
                "toast must preserve scroll offsets and viewport sizes at step {step}"
            );
        } else {
            expected = Some(observed.positions);
        }
    }
}

#[test]
fn view_builds_with_about_cli_search_and_rename_overlays() {
    let mut app = test_app();
    app.navigation_panels.show_about_modal = true;
    app.update_panel.show_cli_install_modal = true;
    app.update_panel.cli_install_modal_show_update_action = true;
    app.update_panel.cli_install_modal_title = "CLI".to_string();
    app.update_panel.cli_install_modal_message = "Install".to_string();
    app.update_panel.cli_install_modal_current_version = "1.0.0".to_string();
    app.update_panel.cli_install_modal_server_version = "1.1.0".to_string();
    app.update_panel.cli_install_modal_show_install_action = true;
    app.search.show_search_overlay = true;
    app.file_tree_interaction.file_tree_rename_path = Some("src/lib.rs".to_string());
    app.file_tree_interaction.file_tree_rename_value = "main.rs".to_string();
    app.session_state.session_rename_id = Some("session-1".to_string());
    app.session_state.session_rename_value = "Session".to_string();

    let _element: iced::Element<'_, Message> = app.view();
}

#[test]
fn view_builds_with_plain_cli_install_modal() {
    let mut app = test_app();
    app.update_panel.show_cli_install_modal = true;
    app.update_panel.cli_install_modal_show_update_action = false;
    app.update_panel.cli_install_modal_title = "Install CLI".to_string();
    app.update_panel.cli_install_modal_message = "Install the CLI to continue".to_string();

    std::hint::black_box(app.view());
}

#[test]
fn view_builds_with_project_edit_and_permission_modals_together() {
    let mut app = test_app();
    app.project_editor.project_edit_path = Some("/workspace/project".to_string());
    app.project_editor.project_edit_name = "Project".to_string();
    app.session_state.permission_modal_request =
        Some(gateway_interaction::PendingPermissionRequestDto {
            id: "permission-1".to_string(),
            session_id: "session-1".to_string(),
            permission: "shell".to_string(),
            patterns: Vec::new(),
            metadata: Map::new(),
            always: Vec::new(),
            tool: None,
        });

    let element: iced::Element<'_, Message> = app.view();

    std::hint::black_box(element);
}

#[test]
fn view_builds_shiju_install_guide() {
    let mut app = test_app();
    app.navigation_tabs.screen = Screen::ShijuSkills;
    app.expert_hub.skill_tab = crate::app::skill_hub::SkillTab::Install;
    app.expert_hub.install_guide.open = true;

    let element: iced::Element<'_, Message> = app.view();

    std::hint::black_box(element);
}

#[test]
fn project_shell_keeps_tab_bar_in_code_and_work_modes() {
    assert!(show_tab_bar(Screen::Project, WorkspaceMode::Work));
    assert!(show_tab_bar(Screen::Project, WorkspaceMode::Code));
    assert!(show_tab_bar(Screen::Home, WorkspaceMode::Work));

    let mut app = test_app();
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    std::hint::black_box(app.view());
}

#[test]
fn mini_companion_routes_none_avatar_without_changing_main_window() {
    let mut app = crate::app::App::new().0;
    let main = iced::window::Id::unique();
    let mini = iced::window::Id::unique();
    app.register_window_ids(main, Some(mini));
    app.pet_state.task_pet_avatar_kind = crate::app::state::TaskPetAvatarKind::None;
    for collapsed in [true, false] {
        app.pet_state.task_pet_collapsed = collapsed;
        let _ = app.view_window(mini);
        let _ = app.view_window(main);
        assert_eq!(app.main_window_id, Some(main));
        assert_eq!(app.theme_for_window(mini).palette().background, iced::Color::TRANSPARENT);
        assert_eq!(
            app.theme_for_window(mini).extended_palette().background.strong.color,
            app.appearance.app_theme.extended_palette().background.strong.color
        );
    }
}

#[test]
fn view_window_renders_multiple_main_windows_independently() {
    use crate::app::state::window_state::MainWindowState;

    let mut app = test_app();
    #[cfg(not(target_arch = "wasm32"))]
    {
        app.startup_state = crate::app::state::NativeStartupState::Ready;
    }
    let win_a = iced::window::Id::unique();
    let win_b = iced::window::Id::unique();
    app.register_window_ids(win_a, None);
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/workspace/shiju".to_owned());

    let mut state_b = MainWindowState::new_default();
    state_b.navigation_tabs.screen = Screen::TaskBoard;
    state_b.navigation_tabs.project_path = Some("/workspace/vibe-game".to_owned());
    app.insert_secondary_window(win_b, state_b);

    let host = crate::app::WindowHost::new(app);
    std::hint::black_box(host.view_window(win_a));
    std::hint::black_box(host.view_window(win_b));
    assert_eq!(host.title_for_window(win_a), "shiju");
    assert_eq!(host.title_for_window(win_b), "识矩 - 任务看板");
}

#[test]
fn cascade_window_position_offsets_secondary_windows_without_overlap() {
    use iced::{Point, window};

    assert!(matches!(
        App::next_main_window_position(true, (120.0, 80.0)),
        window::Position::Centered
    ));
    assert!(matches!(
        App::next_main_window_position(false, (0.0, 0.0)),
        window::Position::Centered
    ));
    assert!(matches!(
        App::next_main_window_position(false, (120.0, 80.0)),
        window::Position::Specific(Point { x, y }) if (x - 148.0).abs() < f32::EPSILON && (y - 108.0).abs() < f32::EPSILON
    ));
    assert!(matches!(
        App::next_main_window_position(false, (148.0, 108.0)),
        window::Position::Specific(Point { x, y }) if (x - 176.0).abs() < f32::EPSILON && (y - 136.0).abs() < f32::EPSILON
    ));
}

#[test]
fn view_builds_with_frosted_wallpaper_and_glass_tokens_across_skeletons() {
    use config_ui::{VisualQualityMode, WindowBackdropMode};
    use desktop_theme::{
        ActiveThemeSkin, AmbientGlowStyle, FrostedCacheKey, GlassStyle, ThemeChrome,
        WindowBackdropPreference,
    };

    let mut app = test_app();
    let background = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../libs/desktop-theme/assets/presets/obsidian-glass/background.webp");
    app.appearance.visual_quality_mode = VisualQualityMode::Ultra;
    app.appearance.window_backdrop_mode = WindowBackdropMode::FollowTheme;
    app.appearance.ambient_glow_enabled = true;
    app.appearance.active_theme_skin = Some(ActiveThemeSkin {
        theme_id: "obsidian-glass".to_string(),
        background_path: Some(background.clone()),
        sidebar_bg_path: Some(background.clone()),
        composer_rim_texture_path: Some(background),
        chrome: ThemeChrome {
            glass_style: Some(GlassStyle::Obsidian),
            blur_radius_px: Some(24),
            ambient_glow: Some(AmbientGlowStyle::FrostStardust),
            window_backdrop: Some(WindowBackdropPreference::Vibrancy),
            ..ThemeChrome::default()
        },
        ..Default::default()
    });
    let expected_key = app
        .appearance
        .refresh_appearance_runtime(desktop_platform::window_backdrop::supports_native_backdrop())
        .or_else(|| app.appearance.expected_frosted_wallpaper_key())
        .expect("obsidian-glass with blur_radius_px > 0 expects a frosted wallpaper key");

    app.appearance.frosted_wallpaper = None;
    let stale_key = FrostedCacheKey {
        blur_radius: expected_key.blur_radius.saturating_add(1),
        ..expected_key.clone()
    };
    let stale_handle = iced::widget::image::Handle::from_rgba(1, 1, vec![1, 2, 3, 255]);
    let _ = app.update(Message::FrostedWallpaperReady {
        key: Box::new(stale_key),
        handle: Box::new(stale_handle),
    });
    assert!(app.appearance.frosted_wallpaper_handle().is_none());

    let ready_handle = iced::widget::image::Handle::from_rgba(1, 1, vec![16, 24, 48, 255]);
    let _ = app.update(Message::FrostedWallpaperReady {
        key: Box::new(expected_key),
        handle: Box::new(ready_handle),
    });
    assert!(app.appearance.frosted_wallpaper_handle().is_some());

    for screen in [Screen::Home, Screen::Project, Screen::Preview] {
        app.navigation_tabs.screen = screen;
        std::hint::black_box(app.view());
    }

    app.navigation_panels.show_system_settings = true;
    app.navigation_panels.system_settings_tab =
        crate::app::components::system_settings::SystemTab::General;
    app.general_settings.general_settings_tab = crate::app::state::GeneralSettingsTab::Interface;
    app.navigation_panels.show_about_modal = true;
    app.notification_state.notifications_expanded = true;
    app.input_feedback.error_message = Some("glass error check".to_string());
    let _ = app.show_success_toast("glass toast check");
    std::hint::black_box(app.view());
}

#[test]
fn general_appearance_settings_update_runtime_tokens_and_ambient_glow() {
    use crate::app::message::{GeneralSettingsMessage, SettingsMessage};
    use config_ui::{VisualQualityMode, WindowBackdropMode};

    let mut app = test_app();
    let _ = app.update(Message::Settings(Box::new(SettingsMessage::General(
        GeneralSettingsMessage::VisualQualityModeSelected(VisualQualityMode::Ultra),
    ))));
    assert_eq!(app.appearance.visual_quality_mode, VisualQualityMode::Ultra);
    assert_eq!(app.appearance.glass_tokens.quality_mode, VisualQualityMode::Ultra);

    let _ = app.update(Message::Settings(Box::new(SettingsMessage::General(
        GeneralSettingsMessage::WindowBackdropModeSelected(WindowBackdropMode::Off),
    ))));
    assert_eq!(app.appearance.window_backdrop_mode, WindowBackdropMode::Off);
    assert!(!app.appearance.native_backdrop_active);

    let _ = app.update(Message::Settings(Box::new(SettingsMessage::General(
        GeneralSettingsMessage::AmbientGlowToggled(false),
    ))));
    assert!(!app.appearance.ambient_glow_enabled);
    assert!(!app.should_animate_ambient_glow());

    let _ = app.update(Message::Settings(Box::new(SettingsMessage::General(
        GeneralSettingsMessage::VisualQualityModeSelected(VisualQualityMode::ReducedTransparency),
    ))));
    assert_eq!(app.appearance.visual_quality_mode, VisualQualityMode::ReducedTransparency);
    assert_eq!(app.appearance.glass_tokens.effective_blur_radius_px, 0);
    assert!(!app.should_animate_ambient_glow());
}
