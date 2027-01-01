use super::notification::{
    Input, Notification, accent_badge_style, compact_action_btn_style, copy_action_btn_style,
    delete_action_btn_style, is_dark_theme, item_glass_style, item_style, notification_copy_label,
    notification_text_editor_style, panel_glass_style, panel_style, view_with_glass,
};

use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};
use iced::widget::button;
use iced::{Background, Color, Theme};

fn background_color(background: Option<Background>) -> Color {
    match background {
        Some(Background::Color(color)) => color,
        _ => panic!("expected color background"),
    }
}

#[test]
fn theme_detection_splits_light_and_dark_palettes() {
    assert!(!is_dark_theme(&Theme::Light));
    assert!(is_dark_theme(&Theme::Dark));
}

#[test]
fn panel_style_uses_elevated_glass_panel_with_hairline_and_diffuse_shadow() {
    let light = panel_style(&Theme::Light);
    let dark = panel_style(&Theme::Dark);

    assert_eq!(light.border.radius.top_left, 22.0);
    assert_eq!(dark.border.radius.top_left, 22.0);
    assert_eq!(light.border.width, 1.0);
    assert_eq!(dark.border.width, 1.0);
    assert!((0.06..=0.10).contains(&light.border.color.a));
    assert!((0.06..=0.10).contains(&dark.border.color.a));
    assert!(matches!(light.background, Some(Background::Gradient(_))));
    assert!(matches!(dark.background, Some(Background::Gradient(_))));
    assert!(dark.shadow.blur_radius >= 28.0);
    assert!(dark.shadow.color.a > light.shadow.color.a);
}

#[test]
fn accent_badge_style_changes_alpha_for_dark_theme() {
    let accent = Color::from_rgb8(0x4D, 0x7C, 0xD6);
    let light = accent_badge_style(&Theme::Light, accent);
    let dark = accent_badge_style(&Theme::Dark, accent);

    assert_eq!(light.border.width, 1.0);
    assert_eq!(dark.border.radius.top_left, 999.0);
    assert!(background_color(dark.background).a > background_color(light.background).a);
    assert!(dark.border.color.a > light.border.color.a);
}

#[test]
fn item_style_sets_glass_card_border_and_shadow() {
    let accent = Color::from_rgb8(0x4D, 0x7C, 0xD6);
    let light = item_style(&Theme::Light, accent);
    let dark = item_style(&Theme::Dark, accent);

    assert_eq!(light.border.radius.top_left, 16.0);
    assert_eq!(dark.border.width, 1.0);
    assert!(matches!(light.background, Some(Background::Gradient(_))));
    assert!(matches!(dark.background, Some(Background::Gradient(_))));
    assert!(dark.shadow.color.a > light.shadow.color.a);
    assert!(light.border.color.a <= 0.16);
    assert!(dark.border.color.a <= 0.24);
}

#[test]
fn glass_notification_view_builds_with_specular_elevated_tokens() {
    let accent = Color::from_rgb8(0x4D, 0x7C, 0xD6);
    let mut tokens =
        resolve_glass_tokens(&Theme::Dark, None, VisualQualityMode::Ultra, false, false);
    tokens.specular_top = Color::WHITE.scale_alpha(0.32);
    tokens.inner_highlight = Color::WHITE.scale_alpha(0.12);

    assert_eq!(panel_glass_style(&tokens).shadow, tokens.shadow_elevated);
    assert_eq!(item_glass_style(&tokens, accent).border.radius.top_left, 16.0);

    let notifications = vec![Notification {
        localized_message: None,
        id: 1,
        message: "glass toast".to_string(),
        created_at: web_time::SystemTime::now(),
    }];
    let editors = std::collections::HashMap::new();
    let element = view_with_glass(
        Input {
            desktop_locale: config_ui::DesktopLocale::SimplifiedChinese,
            notifications: &notifications,
            notification_editors: &editors,
            copied_notification_id: None,
            notifications_scroll_id: iced::widget::Id::unique(),
        },
        Some(&tokens),
    );
    std::hint::black_box(element);
}

#[test]
fn compact_copy_and_delete_button_styles_keep_expected_semantics() {
    let compact = compact_action_btn_style(&Theme::Light, button::Status::Active);
    let not_copied = copy_action_btn_style(&Theme::Light, button::Status::Active, false);
    let copied = copy_action_btn_style(&Theme::Light, button::Status::Active, true);
    let delete = delete_action_btn_style(&Theme::Dark, button::Status::Active);

    assert_eq!(compact.border.radius.top_left, 999.0);
    assert_eq!(not_copied.text_color, compact.text_color);
    assert_ne!(copied.text_color, compact.text_color);
    assert_ne!(delete.text_color, compact.text_color);
    assert!(delete.border.color.a > 0.0);
}

#[test]
fn copied_and_delete_styles_apply_semantic_colors_in_both_themes() {
    for theme in [Theme::Light, Theme::Dark] {
        let compact = compact_action_btn_style(&theme, button::Status::Hovered);
        let copied = copy_action_btn_style(&theme, button::Status::Hovered, true);
        let delete = delete_action_btn_style(&theme, button::Status::Hovered);

        assert_ne!(copied.text_color, compact.text_color);
        assert_ne!(delete.text_color, compact.text_color);
        assert!(copied.border.color.a > 0.0);
        assert!(delete.border.color.a > 0.0);
    }
}

#[test]
fn notification_copy_label_and_text_editor_style_reflect_copy_and_theme_state() {
    assert_eq!(notification_copy_label(false), "复制");
    assert_eq!(notification_copy_label(true), "✓");

    let light = notification_text_editor_style(&Theme::Light);
    let dark = notification_text_editor_style(&Theme::Dark);

    assert_eq!(light.border.width, 0.0);
    assert_eq!(light.background, Background::Color(Color::TRANSPARENT));
    assert_ne!(light.selection, dark.selection);
    assert!(light.selection.a > dark.selection.a);
}
