use super::*;
use crate::app::{Screen, message::ViewMessage, state::window_state::MainWindowState};
use desktop_navigation::components::top_bar::types::AppTab;
use iced::advanced::{clipboard, renderer::Headless};
use iced::{Font, Pixels};
use iced_runtime::UserInterface;

#[derive(Default)]
struct Labels(Vec<String>);

impl widget::Operation for Labels {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn widget::Operation)) {
        visit(self);
    }

    fn text(&mut self, _: Option<&widget::Id>, _: Rectangle, text: &str) {
        self.0.push(text.to_owned());
    }
}

fn render(
    ui: &mut UserInterface<'_, Message, Theme, Renderer>,
    renderer: &mut Renderer,
    theme: &Theme,
) -> Vec<String> {
    let cursor = mouse::Cursor::Unavailable;
    let _ = ui.update(
        &[Event::Window(window::Event::RedrawRequested(iced::time::Instant::now()))],
        cursor,
        renderer,
        &mut clipboard::Null,
        &mut Vec::new(),
    );
    ui.draw(renderer, theme, &renderer::Style { text_color: theme.palette().text }, cursor);
    let mut labels = Labels::default();
    ui.operate(renderer, &mut labels);
    labels.0
}

#[tokio::test]
async fn background_windows_render_their_own_tabs_and_git_content_across_focus_changes() {
    let mut renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
        .await
        .expect("headless renderer");
    let mut app = App::new().0;
    app.startup_state = crate::app::state::NativeStartupState::Ready;
    app.general_settings.desktop_locale = config_ui::DesktopLocale::SimplifiedChinese;
    let home = window::Id::unique();
    let git = window::Id::unique();
    app.register_window_ids(home, None);
    app.navigation_tabs.screen = Screen::Home;
    app.navigation_tabs.open_tabs.push(AppTab {
        id: "usage".into(),
        title: "A".into(),
        screen: Screen::Usage,
        project_path: None,
    });
    app.main_tabs.aliases.insert("usage".into(), "窗口甲".into());

    let mut second = MainWindowState::for_new_window(&app);
    second.navigation_tabs.screen = Screen::GitWorkbench;
    second.navigation_tabs.open_tabs.push(AppTab {
        id: "git_workbench".into(),
        title: "Git".into(),
        screen: Screen::GitWorkbench,
        project_path: None,
    });
    second.navigation_tabs.active_tab_id = Some("git_workbench".into());
    second.main_tabs.aliases.insert("git_workbench".into(), "窗口乙".into());
    app.insert_secondary_window(git, second);
    let mut host = WindowHost::new(app);
    for (focused, theme) in [(home, Theme::Dark), (git, Theme::Light)] {
        let _ = host.update(Message::View(Box::new(ViewMessage::WindowFocused(focused))));
        let size = Size::new(1200.0, 800.0);
        let mut a =
            UserInterface::build(host.view_window(home), size, Default::default(), &mut renderer);
        let mut b =
            UserInterface::build(host.view_window(git), size, Default::default(), &mut renderer);
        for _ in 0..2 {
            let labels_a = render(&mut a, &mut renderer, &theme);
            let labels_b = render(&mut b, &mut renderer, &theme);
            assert!(labels_a.iter().any(|s| s == "窗口甲"));
            assert!(!labels_a.iter().any(|s| s == "窗口乙"));
            assert!(labels_b.iter().any(|s| s == "窗口乙"));
            assert!(labels_b.iter().any(|s| s == "请选择项目"));
            assert!(!labels_b.iter().any(|s| s == "窗口甲"));
        }
        host.active(|app| {
            assert_eq!(app.main_windows.active_id(), Some(focused));
            assert_eq!(app.main_window_id, Some(focused));
            assert!(!app.main_windows.is_background_update());
        });
    }

    let _ = host.update(Message::View(Box::new(ViewMessage::WindowClosed(git))));
    host.active(|app| assert_eq!(app.main_windows.active_id(), Some(home)));
    let mut remaining = UserInterface::build(
        host.view_window(home),
        Size::new(1200.0, 800.0),
        Default::default(),
        &mut renderer,
    );
    let labels = render(&mut remaining, &mut renderer, &Theme::Light);
    assert!(labels.iter().any(|s| s == "窗口甲"));
    assert!(!labels.iter().any(|s| s == "窗口乙"));
}

#[test]
fn window_style_switches_background_transparency_with_native_backdrop() {
    use iced::theme::Base;

    let mut app = App::new().0;
    app.appearance.native_backdrop_active = false;
    let host_opaque = WindowHost::new(app);
    assert_eq!(
        host_opaque.window_style(&Theme::Dark).background_color,
        Theme::Dark.base().background_color
    );

    let mut app = App::new().0;
    app.appearance.native_backdrop_active = true;
    let host_transparent = WindowHost::new(app);
    assert_eq!(
        host_transparent.window_style(&Theme::Dark).background_color,
        iced::Color::TRANSPARENT
    );
}

#[test]
fn native_backdrop_mapping_and_window_targeting_exclude_companion_window() {
    use config_ui::{VisualQualityMode, WindowBackdropMode};
    use desktop_platform::window_backdrop::NativeWindowBackdrop;
    use desktop_theme::WindowBackdropPreference;

    assert_eq!(
        App::map_window_backdrop_preference(WindowBackdropPreference::None),
        NativeWindowBackdrop::None
    );
    assert_eq!(
        App::map_window_backdrop_preference(WindowBackdropPreference::Vibrancy),
        NativeWindowBackdrop::UnderWindowVibrancy
    );
    assert_eq!(
        App::map_window_backdrop_preference(WindowBackdropPreference::Mica),
        NativeWindowBackdrop::Mica
    );
    assert_eq!(
        App::map_window_backdrop_preference(WindowBackdropPreference::Acrylic),
        NativeWindowBackdrop::Acrylic
    );
    assert_eq!(
        App::map_window_backdrop_preference(WindowBackdropPreference::LiquidGlass),
        NativeWindowBackdrop::LiquidGlass
    );

    let mut app = App::new().0;
    let main_a = window::Id::unique();
    let main_b = window::Id::unique();
    let pet = window::Id::unique();
    app.register_window_ids(main_a, Some(pet));
    app.insert_secondary_window(main_b, MainWindowState::for_new_window(&app));

    let targets = app.main_window_ids();
    assert_eq!(targets, vec![main_a, main_b]);
    assert!(!targets.contains(&pet));

    app.appearance.window_backdrop_mode = WindowBackdropMode::NativeVibrancy;
    app.appearance.visual_quality_mode = VisualQualityMode::ReducedTransparency;
    assert_eq!(app.effective_native_backdrop(), NativeWindowBackdrop::None);

    app.appearance.visual_quality_mode = VisualQualityMode::Ultra;
    app.appearance.window_backdrop_mode = WindowBackdropMode::Off;
    assert_eq!(app.effective_native_backdrop(), NativeWindowBackdrop::None);
}

#[test]
fn ambient_glow_gating_and_idle_frame_preservation_remain_consistent() {
    use crate::app::message::{GeneralSettingsMessage, SettingsMessage};
    use config_ui::VisualQualityMode;
    use desktop_theme::{AmbientGlowStyle, FrostedCacheKey};

    let mut app = App::new().0;
    let main = window::Id::unique();
    app.register_window_ids(main, None);
    app.main_window_focused = true;
    app.appearance.visual_quality_mode = VisualQualityMode::Ultra;
    app.appearance.ambient_glow_enabled = true;
    app.appearance.glass_tokens.quality_mode = VisualQualityMode::Ultra;
    app.appearance.glass_tokens.effective_ambient_glow = AmbientGlowStyle::FrostStardust;

    assert!(app.should_animate_ambient_glow());
    let _ = app.update(Message::AmbientGlowTick);
    assert!(app.ambient_glow_phase > 0.0);
    assert!((app.effective_ambient_glow_phase() - app.ambient_glow_phase).abs() < f32::EPSILON);

    // Balanced mode uses static phase 0.0 and disables the animation subscription.
    app.appearance.visual_quality_mode = VisualQualityMode::Balanced;
    app.appearance.glass_tokens.quality_mode = VisualQualityMode::Balanced;
    assert!(!app.should_animate_ambient_glow());
    assert_eq!(app.effective_ambient_glow_phase(), 0.0);

    // ReducedTransparency disables animation and never breaks idle-frame preservation.
    app.appearance.visual_quality_mode = VisualQualityMode::ReducedTransparency;
    app.appearance.glass_tokens.quality_mode = VisualQualityMode::ReducedTransparency;
    assert!(!app.should_animate_ambient_glow());
    assert_eq!(app.effective_ambient_glow_phase(), 0.0);

    // Re-enable Ultra, then unfocus window -> animation immediately stops & resets.
    app.appearance.visual_quality_mode = VisualQualityMode::Ultra;
    app.appearance.glass_tokens.quality_mode = VisualQualityMode::Ultra;
    assert!(app.should_animate_ambient_glow());
    let _ = app.update(Message::View(Box::new(ViewMessage::WindowUnfocused(main))));
    assert!(!app.main_window_focused);
    assert!(!app.should_animate_ambient_glow());
    assert_eq!(app.ambient_glow_phase, 0.0);

    // Idle polls still preserve the frame while unfocused and glow is disabled.
    assert!(app.can_preserve_idle_frame(&Message::Settings(Box::new(SettingsMessage::General(
        GeneralSettingsMessage::TrayTick,
    )))));
    assert!(!app.can_preserve_idle_frame(&Message::AmbientGlowTick));

    // Re-focusing restores animation eligibility.
    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(main))));
    assert!(app.main_window_focused);
    assert!(app.should_animate_ambient_glow());

    // Stale frosted wallpaper completions are discarded without mutating state.
    let stale_key = FrostedCacheKey {
        source_path: std::path::PathBuf::from("/nonexistent/stale.webp"),
        blur_radius: 18,
        is_dark: true,
    };
    let handle = iced::widget::image::Handle::from_rgba(1, 1, vec![0, 0, 0, 255]);
    let _ = app.update(Message::FrostedWallpaperReady {
        key: Box::new(stale_key),
        handle: Box::new(handle),
    });
    assert!(app.appearance.frosted_wallpaper_handle().is_none());
}

#[tokio::test]
async fn title_theme_and_style_reads_preserve_live_multi_window_frame() {
    let mut renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
        .await
        .expect("headless renderer");
    let mut app = App::new().0;
    app.startup_state = crate::app::state::NativeStartupState::Ready;
    let first = window::Id::unique();
    let second = window::Id::unique();
    app.register_window_ids(first, None);
    app.navigation_tabs.screen = Screen::Home;
    let mut second_state = MainWindowState::for_new_window(&app);
    second_state.navigation_tabs.screen = Screen::GitWorkbench;
    app.insert_secondary_window(second, second_state);
    let host = WindowHost::new(app);

    let size = Size::new(1200.0, 800.0);
    let mut ui =
        UserInterface::build(host.view_window(second), size, Default::default(), &mut renderer);
    let _ = render(&mut ui, &mut renderer, &Theme::Dark);
    assert!(host.has_live_frame(), "rendering a secondary window should establish a live frame");

    let title_first = host.title_for_window(first);
    let title_second = host.title_for_window(second);
    let theme_first = host.theme_for_window(first);
    let _style = host.window_style(&theme_first);

    assert!(
        host.has_live_frame(),
        "title_for_window/theme_for_window/window_style must not drop the live frame"
    );
    assert!(!title_first.is_empty());
    assert!(!title_second.is_empty());
}

#[test]
fn switching_windows_preserves_per_window_sidebar_projection_cache() {
    let mut app = App::new().0;
    let first = window::Id::unique();
    let second = window::Id::unique();
    app.register_window_ids(first, None);
    app.navigation_mode.workspace_mode = crate::app::state::WorkspaceMode::Work;
    app.navigation_tabs.project_path = Some("/workspace-a".into());
    app.workspace_state.recent_projects = vec!["/workspace-a".into(), "/workspace-b".into()];

    let mut second_state = MainWindowState::for_new_window(&app);
    second_state.navigation_mode.workspace_mode = crate::app::state::WorkspaceMode::Work;
    second_state.navigation_tabs.project_path = Some("/workspace-b".into());
    app.insert_secondary_window(second, second_state);

    drop(crate::app::views::project::view(&app));
    let first_sidebar = app
        .session_ui_projection
        .sidebar
        .borrow()
        .clone()
        .expect("primary window view should populate sidebar projection");

    assert!(app.swap_in_window(second));
    assert!(
        app.session_ui_projection.sidebar.borrow().is_none(),
        "fresh secondary window starts with its own unpopulated sidebar cache"
    );
    drop(crate::app::views::project::view(&app));
    let second_sidebar = app
        .session_ui_projection
        .sidebar
        .borrow()
        .clone()
        .expect("secondary window view should populate its own sidebar projection");

    assert!(app.swap_in_window(first));
    let restored_first = app
        .session_ui_projection
        .sidebar
        .borrow()
        .clone()
        .expect("primary window sidebar projection must survive switching away and back");
    assert!(std::sync::Arc::ptr_eq(&first_sidebar, &restored_first));

    assert!(app.swap_in_window(second));
    let restored_second = app
        .session_ui_projection
        .sidebar
        .borrow()
        .clone()
        .expect("secondary window sidebar projection must survive switching away and back");
    assert!(std::sync::Arc::ptr_eq(&second_sidebar, &restored_second));
}

#[tokio::test]
async fn multi_window_rebuilt_frame_requests_redraw_on_pointer_move_until_synced() {
    let mut renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
        .await
        .expect("headless renderer");
    let mut app = App::new().0;
    app.startup_state = crate::app::state::NativeStartupState::Ready;
    let first = window::Id::unique();
    let second = window::Id::unique();
    app.register_window_ids(first, None);
    app.insert_secondary_window(second, MainWindowState::for_new_window(&app));
    let host = WindowHost::new(app);

    let size = Size::new(1200.0, 800.0);
    let mut first_ui =
        UserInterface::build(host.view_window(first), size, Default::default(), &mut renderer);
    let mut second_ui =
        UserInterface::build(host.view_window(second), size, Default::default(), &mut renderer);
    let _ = render(&mut first_ui, &mut renderer, &Theme::Dark);
    let _ = render(&mut second_ui, &mut renderer, &Theme::Dark);

    // Switching back to the first window rebuilds its Frame; pointer motion must trigger a redraw
    // so reconstructed widgets receive RedrawRequested and initialize hover state.
    let cursor = mouse::Cursor::Available(iced::Point::new(120.0, 12.0));
    let move_event = Event::Mouse(mouse::Event::CursorMoved { position: iced::Point::new(120.0, 12.0) });
    let (state, _) = first_ui.update(
        std::slice::from_ref(&move_event),
        cursor,
        &mut renderer,
        &mut clipboard::Null,
        &mut Vec::new(),
    );
    assert!(
        matches!(
            state,
            iced_runtime::user_interface::State::Updated {
                redraw_request: window::RedrawRequest::NextFrame,
                ..
            }
        ),
        "pointer move on rebuilt multi-window frame must request redraw, got {state:?}"
    );

    let _ = first_ui.update(
        &[Event::Window(window::Event::RedrawRequested(iced::time::Instant::now()))],
        cursor,
        &mut renderer,
        &mut clipboard::Null,
        &mut Vec::new(),
    );
    let (state_after_sync, _) = first_ui.update(
        &[move_event],
        cursor,
        &mut renderer,
        &mut clipboard::Null,
        &mut Vec::new(),
    );
    assert!(
        matches!(
            state_after_sync,
            iced_runtime::user_interface::State::Updated {
                redraw_request: window::RedrawRequest::Wait,
                ..
            }
        ),
        "stationary hover after RedrawRequested sync should not force extra redraws, got {state_after_sync:?}"
    );
}
