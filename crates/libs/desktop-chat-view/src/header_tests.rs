use super::header::*;
use desktop_ui_controls::glass::{ChromeDensity, VisualQualityMode, resolve_glass_tokens};
use iced::widget::{button, svg};
use iced::{Background, Color, Gradient, Theme};

fn background_color(background: Option<Background>) -> Color {
    match background {
        Some(Background::Color(color)) => color,
        _ => panic!("expected color background"),
    }
}

fn background_sample(background: Option<Background>) -> Color {
    match background {
        Some(Background::Color(color)) => color,
        Some(Background::Gradient(Gradient::Linear(linear))) => {
            linear
                .stops
                .into_iter()
                .flatten()
                .next()
                .expect("gradient should contain at least one stop")
                .color
        }
        other => panic!("expected color or linear gradient background, got {other:?}"),
    }
}

fn sample_session(id: &str, directory: &str) -> session_info::Info {
    session_info::Info {
        id: id.to_string(),
        slug: format!("{id}-slug"),
        project_id: "project".to_string(),
        directory: directory.to_string(),
        parent_id: None,
        summary: None,
        share: None,
        title: format!("{id} title"),
        version: "1".to_string(),
        time: session_info::TimeInfo { created: 1, updated: 2, compacting: None, archived: None },
        permission: None,
        fork_execution_started: None,
        revert: None,
    }
}

#[test]
fn task_475_test_module_is_wired() {
    let path = std::path::Path::new(file!());

    assert!(path.ends_with("header_tests.rs"));
}

#[test]
fn round_icon_button_style_is_transparent_when_idle_and_soft_glass_on_hover_and_press() {
    for (theme, is_dark) in [(Theme::Light, false), (Theme::Dark, true)] {
        let idle = round_icon_button_style(&theme, button::Status::Active, true);
        let disabled_status = round_icon_button_style(&theme, button::Status::Disabled, true);
        let disabled_flag = round_icon_button_style(&theme, button::Status::Active, false);
        let hovered = round_icon_button_style(&theme, button::Status::Hovered, true);
        let pressed = round_icon_button_style(&theme, button::Status::Pressed, true);

        assert_eq!(background_color(idle.background), Color::TRANSPARENT);
        assert_eq!(background_color(disabled_status.background), Color::TRANSPARENT);
        assert_eq!(background_color(disabled_flag.background), Color::TRANSPARENT);

        let hover_bg = background_color(hovered.background);
        let press_bg = background_color(pressed.background);
        assert!(hover_bg.a > 0.0 && hover_bg.a < press_bg.a);
        assert_eq!(idle.border.width, 0.0);
        assert_eq!(idle.border.radius.top_left, 999.0);
        assert_eq!(idle.shadow.blur_radius, 0.0);

        if is_dark {
            assert!((hover_bg.a - 0.09).abs() < 1e-5);
            assert!((press_bg.a - 0.15).abs() < 1e-5);
        } else {
            assert!((hover_bg.a - 0.06).abs() < 1e-5);
            assert!((press_bg.a - 0.11).abs() < 1e-5);
        }

        assert!((idle.text_color.a - 0.74).abs() < 1e-5);
        assert!((hovered.text_color.a - 0.96).abs() < 1e-5);
        assert!((pressed.text_color.a - 0.96).abs() < 1e-5);
        assert!(disabled_flag.text_color.a < idle.text_color.a);
    }
}

#[test]
fn header_icon_color_raises_opacity_on_hover() {
    for theme in [Theme::Light, Theme::Dark] {
        let idle = header_icon_color(&theme, svg::Status::Idle);
        let hovered = header_icon_color(&theme, svg::Status::Hovered);

        assert!((idle.a - 0.74).abs() < 1e-5);
        assert!((hovered.a - 0.96).abs() < 1e-5);
    }
}

#[test]
fn workspace_badge_styles_cover_theme_and_primary_variants() {
    for theme in [Theme::Light, Theme::Dark] {
        for is_primary in [true, false] {
            let style = session_workspace_badge_style(&theme, is_primary);

            assert!(style.background.is_some());
            assert_eq!(style.border.width, 1.0);
            assert_eq!(style.border.radius.top_left, 999.0);
            assert!(style.text_color.is_some());
        }
    }

    let dark_primary =
        background_color(session_workspace_badge_style(&Theme::Dark, true).background);
    assert!(
        dark_primary.a < 0.25,
        "dark primary badge should be translucent glass, not opaque gray"
    );

    let primary = background_color(session_workspace_badge_style(&Theme::Light, true).background);
    let secondary =
        background_color(session_workspace_badge_style(&Theme::Light, false).background);

    assert_ne!(primary, secondary);
}

#[test]
fn return_to_parent_button_style_uses_readable_dark_theme_text() {
    let active = return_to_parent_button_style(&Theme::Dark, button::Status::Active);
    let hovered = return_to_parent_button_style(&Theme::Dark, button::Status::Hovered);
    let pressed = return_to_parent_button_style(&Theme::Dark, button::Status::Pressed);

    assert_eq!(active.text_color, Theme::Dark.palette().text.scale_alpha(0.92));
    assert_eq!(hovered.text_color, Theme::Dark.palette().text.scale_alpha(0.96));
    assert_eq!(pressed.text_color, Theme::Dark.palette().text.scale_alpha(0.96));
}

#[test]
fn status_badge_styles_use_expected_surfaces() {
    let running = running_status_badge_style(Color::from_rgb8(239, 68, 68));
    let queued = queued_status_badge_style();
    let text_style = colored_text_style(Color::from_rgb8(46, 184, 114));

    assert!(running.background.is_some());
    assert!(queued.background.is_some());
    assert_eq!(running.border.radius.top_left, 999.0);
    assert_eq!(queued.text_color, Some(Color::from_rgb8(245, 158, 11)));
    assert_eq!(text_style.color, Some(Color::from_rgb8(46, 184, 114)));
}

#[test]
fn header_surface_style_is_transparent() {
    let style = header_surface_style(&Theme::Dark, None);

    assert!(style.background.is_none());
    assert_eq!(style.border.width, 0.0);
    assert_eq!(style.border.color, Color::TRANSPARENT);
}

#[test]
fn header_density_metrics_and_glass_styles_tighten_minimal_mode() {
    let minimal = header_layout_metrics(ChromeDensity::Minimal);
    let balanced = header_layout_metrics(ChromeDensity::Balanced);
    let compact = header_layout_metrics(ChromeDensity::Compact);

    assert!(minimal.padding_vertical < balanced.padding_vertical);
    assert!(minimal.control_spacing < balanced.control_spacing);
    assert!(minimal.icon_button_size < balanced.icon_button_size);
    assert!(!minimal.show_primary_workspace_badge);
    assert!(balanced.show_primary_workspace_badge);
    assert!(compact.show_primary_workspace_badge);

    let mut minimal_tokens =
        resolve_glass_tokens(&Theme::Dark, None, VisualQualityMode::Ultra, false, false);
    minimal_tokens.chrome_density = ChromeDensity::Minimal;
    let balanced_tokens =
        resolve_glass_tokens(&Theme::Dark, None, VisualQualityMode::Ultra, false, false);

    assert!(
        header_surface_style_with_tokens(&Theme::Dark, None, Some(&minimal_tokens))
            .background
            .is_none()
    );
    assert!(
        header_surface_style_with_tokens(&Theme::Dark, None, Some(&balanced_tokens))
            .background
            .is_some()
    );

    let sessions = vec![
        sample_session("primary", "/workspace/main"),
        sample_session("worktree", "/workspace/worktrees/feat"),
    ];
    let project_sessions = std::collections::HashMap::new();
    let make_input = |id: &str| HeaderInput {
        active_session_id: Some(id.to_string()),
        sessions: &sessions,
        project_sessions: &project_sessions,
        project_path: Some("/workspace/main".to_string()),
        desktop_locale: config_ui::DesktopLocale::SimplifiedChinese,
        chat_panel_mode: false,
        fullscreen: false,
        half_fullscreen: false,
        show_session_actions_popover: false,
        status_animation_frame: 0,
        title: "Test Session".to_string(),
        usage_percent: 25.0,
        usage_details: (100, 1000, 0.01, 100),
        input_limit: 1000,
        limit_is_default: false,
        runtime: (false, 0, false),
        now_ms: 0,
        header_background: None,
    };

    let primary_input = make_input("primary");
    assert!(session_workspace_badge_with_tokens(&primary_input, Some(&balanced_tokens)).is_some());
    assert!(session_workspace_badge_with_tokens(&primary_input, Some(&minimal_tokens)).is_none());

    let worktree_input = make_input("worktree");
    assert!(session_workspace_badge_with_tokens(&worktree_input, Some(&minimal_tokens)).is_some());

    let header = chat_header_with_glass(
        &primary_input,
        std::convert::identity,
        None,
        true,
        Some(&minimal_tokens),
    );
    assert_eq!(header.as_widget().children().len(), 4);
}

#[test]
fn session_actions_button_style_covers_all_status_and_theme_paths() {
    for theme in [Theme::Light, Theme::Dark] {
        for status in [
            button::Status::Active,
            button::Status::Hovered,
            button::Status::Pressed,
            button::Status::Disabled,
        ] {
            let style = session_actions_button_style(&theme, status);

            assert_eq!(style.border.width, 0.0);
            assert_eq!(style.text_color, theme.palette().text);
            let background = background_color(style.background);
            match status {
                button::Status::Active | button::Status::Disabled => {
                    assert_eq!(background, Color::TRANSPARENT);
                }
                button::Status::Hovered | button::Status::Pressed => {
                    assert_ne!(background, Color::TRANSPARENT);
                }
            }
        }
    }
}

#[test]
fn session_actions_popover_style_covers_light_and_dark_surfaces() {
    let light = session_actions_popover_style(&Theme::Light);
    let dark = session_actions_popover_style(&Theme::Dark);

    assert!(light.background.is_some());
    assert!(dark.background.is_some());
    assert_eq!(light.border.width, 1.0);
    assert_eq!(dark.border.width, 1.0);
    assert_eq!(light.border.radius.top_left, 12.0);
    assert_eq!(dark.border.radius.top_left, 12.0);
    assert_ne!(background_sample(light.background), background_sample(dark.background));
    assert!(dark.shadow.blur_radius > 0.0);
}
