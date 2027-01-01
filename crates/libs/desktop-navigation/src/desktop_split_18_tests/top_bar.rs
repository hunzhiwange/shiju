use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};
use iced::{Background, Theme};

#[test]
fn top_bar_height_remains_28_pixels_for_project_layout() {
    assert_eq!(crate::components::top_bar::TOP_BAR_HEIGHT, 28.0);
}

#[test]
fn top_bar_style_uses_glass_tokens_without_border_seam_or_shadow() {
    for theme in [Theme::Light, Theme::Dark] {
        let tokens = resolve_glass_tokens(&theme, None, VisualQualityMode::Balanced, false, false);
        let style = crate::components::top_bar::top_bar_style(&theme);

        assert_eq!(style.text_color, Some(tokens.text_primary));
        assert_eq!(style.border.width, 0.0);
        assert_eq!(style.border.radius.top_left, 0.0);
        assert_eq!(style.border.radius.top_right, 0.0);
        assert_eq!(style.border.radius.bottom_right, 0.0);
        assert_eq!(style.border.radius.bottom_left, 0.0);
        assert_eq!(style.shadow, Default::default());
        assert!(
            matches!(style.background, Some(Background::Gradient(_))),
            "expected top bar style to use a vertical glass gradient background"
        );
    }
}
