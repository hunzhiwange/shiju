use iced::widget::button;
use iced::{Background, Color, Element, Theme, Vector};

use super::Message;

fn keep_element(element: Element<'_, Message>) {
    std::hint::black_box(element);
}

fn background_color(background: Option<Background>) -> Color {
    match background {
        Some(Background::Color(color)) => color,
        other => panic!("expected color background, got {other:?}"),
    }
}

#[test]
fn test_module_is_wired() {
    let module = std::hint::black_box(module_path!());

    assert!(module.ends_with("header_tests"));
}

#[test]
fn render_builds_home_header_from_default_state() {
    keep_element(header());
}

fn header() -> Element<'static, Message> {
    super::render(
        desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        iced::widget::Id::unique(),
        iced::widget::Space::new().into(),
        std::convert::identity,
    )
}

#[test]
fn render_keeps_three_header_sections_and_three_project_actions() {
    let header = header();

    assert_eq!(header.as_widget().size().width, iced::Length::Fill);

    let root_children = header.as_widget().children();
    assert_eq!(root_children.len(), 3);
    assert_eq!(root_children[1].children.len(), 2);
    assert_eq!(root_children[2].children.len(), 3);
}

#[test]
fn app_chip_builds_tooltip_with_supplied_action() {
    keep_element(super::app_chip(
        desktop_assets::assets::Icon::Grid1x2,
        "应用中心",
        Color::from_rgb8(0x35, 0x85, 0xD6),
        Message::OpenApps,
    ));
}

#[test]
fn home_apps_bar_scroll_changed_preserves_relative_offset() {
    for relative_x in [0.0, 0.375, 1.0] {
        match super::home_apps_bar_scroll_changed(relative_x) {
            Message::HomeAppsBarScrollChanged(actual) => {
                assert_eq!(actual, relative_x);
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }
}

#[test]
fn home_apps_bar_scroll_changed_forwards_out_of_range_offsets_without_clamping() {
    for relative_x in [-0.25, 1.25] {
        match super::home_apps_bar_scroll_changed(relative_x) {
            Message::HomeAppsBarScrollChanged(actual) => {
                assert_eq!(actual, relative_x);
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }
}

#[test]
fn header_container_style_uses_glass_card_hairline_and_radius() {
    use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};

    for theme in [Theme::Light, Theme::Dark] {
        let tokens = resolve_glass_tokens(&theme, None, VisualQualityMode::Balanced, false, false);
        let style = super::header_container_style(&theme);

        assert_eq!(style.border.width, 1.0);
        assert_eq!(style.border.color, tokens.hairline);
        assert_eq!(style.border.radius.top_left, 20.0);
        assert!(matches!(style.background, Some(Background::Gradient(_))));
        assert_eq!(style.shadow, tokens.shadow_card);
    }
}

#[test]
fn app_chip_icon_style_uses_accent_color() {
    let accent = Color::from_rgb8(0x35, 0x85, 0xD6);

    assert_eq!(super::app_chip_icon_style(accent).color, Some(accent));
}

#[test]
fn app_chip_button_style_covers_light_interaction_states() {
    use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};

    let theme = Theme::Light;
    let tokens = resolve_glass_tokens(&theme, None, VisualQualityMode::Balanced, false, false);
    let accent = Color::from_rgb8(0x35, 0x85, 0xD6);
    let active = super::app_chip_button_style(&theme, button::Status::Active, accent);
    let hovered = super::app_chip_button_style(&theme, button::Status::Hovered, accent);
    let pressed = super::app_chip_button_style(&theme, button::Status::Pressed, accent);
    let disabled = super::app_chip_button_style(&theme, button::Status::Disabled, accent);

    assert_eq!(background_color(active.background), accent.scale_alpha(0.14));
    assert_eq!(background_color(hovered.background), accent.scale_alpha(0.22));
    assert_eq!(background_color(pressed.background), accent.scale_alpha(0.30));
    assert_eq!(background_color(disabled.background), accent.scale_alpha(0.14));
    assert_eq!(hovered.border.color, accent.scale_alpha(0.34));
    assert_eq!(active.border.color, tokens.hairline);
    assert_eq!(active.border.radius.top_left, 999.0);
    assert_eq!(active.shadow.color, Color::BLACK.scale_alpha(0.05));
    assert_eq!(active.text_color, tokens.text_primary);
}

#[test]
fn app_chip_button_style_covers_dark_interaction_states() {
    use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};

    let theme = Theme::Dark;
    let tokens = resolve_glass_tokens(&theme, None, VisualQualityMode::Balanced, false, false);
    let accent = Color::from_rgb8(0x35, 0x85, 0xD6);
    let active = super::app_chip_button_style(&theme, button::Status::Active, accent);
    let hovered = super::app_chip_button_style(&theme, button::Status::Hovered, accent);
    let pressed = super::app_chip_button_style(&theme, button::Status::Pressed, accent);

    assert_eq!(background_color(active.background), accent.scale_alpha(0.14));
    assert_eq!(background_color(hovered.background), accent.scale_alpha(0.22));
    assert_eq!(background_color(pressed.background), accent.scale_alpha(0.30));
    assert_eq!(active.border.color, tokens.hairline);
    assert_eq!(hovered.border.color, accent.scale_alpha(0.38));
    assert_eq!(active.shadow.color, Color::BLACK.scale_alpha(0.14));
    assert_eq!(active.shadow.offset, Vector::new(0.0, 4.0));
    assert_eq!(active.shadow.blur_radius, 12.0);
    assert_eq!(hovered.shadow.blur_radius, 16.0);
}

#[test]
fn app_chip_tooltip_style_uses_elevated_glass_surface_across_themes() {
    use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};

    for theme in [Theme::Dark, Theme::Light] {
        let tokens = resolve_glass_tokens(&theme, None, VisualQualityMode::Balanced, false, false);
        let style = super::app_chip_tooltip_style(&theme);

        assert!(style.background.is_some());
        assert_eq!(style.text_color, Some(tokens.text_primary));
        assert_eq!(style.border.width, 1.0);
        assert!(style.border.radius.top_left >= 8.0);
        assert!(style.shadow.blur_radius >= 12.0);
        assert!(!style.snap);
    }
}

#[test]
fn render_with_glass_builds_dark_light_and_reduced_transparency_headers() {
    use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};

    for theme in [Theme::Dark, Theme::Light] {
        for mode in [
            VisualQualityMode::Ultra,
            VisualQualityMode::Balanced,
            VisualQualityMode::ReducedTransparency,
        ] {
            let tokens = resolve_glass_tokens(&theme, None, mode, false, false);
            keep_element(super::render_with_glass(
                desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
                iced::widget::Id::unique(),
                iced::widget::Space::new().into(),
                Some(&tokens),
                std::convert::identity,
            ));
        }
    }
}
