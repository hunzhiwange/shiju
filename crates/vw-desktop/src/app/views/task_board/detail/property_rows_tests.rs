use super::{
    hairline_divider, picker_panel, picker_panel_glass_style, picker_panel_style,
    picker_panel_with_glass,
};
use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};
use iced::{Background, Theme};

#[test]
fn picker_panel_style_uses_elevated_glass_tokens_across_themes() {
    for theme in [Theme::Dark, Theme::Light] {
        for mode in [
            VisualQualityMode::Ultra,
            VisualQualityMode::Balanced,
            VisualQualityMode::ReducedTransparency,
        ] {
            let tokens = resolve_glass_tokens(&theme, None, mode, false, false);
            let style = picker_panel_glass_style(&tokens);

            assert_eq!(style.border.width, 1.0);
            assert!(
                (10.0..=14.0).contains(&style.border.radius.top_left),
                "unexpected picker radius: {}",
                style.border.radius.top_left
            );
            assert_eq!(style.shadow, tokens.shadow_elevated);
            assert!(matches!(style.background, Some(Background::Gradient(_))));
        }

        let fallback = picker_panel_style(&theme);
        assert_eq!(fallback.border.width, 1.0);
        assert!(fallback.background.is_some());
    }
}

#[test]
fn picker_panel_and_hairline_divider_build_with_and_without_tokens() {
    for theme in [Theme::Dark, Theme::Light] {
        let tokens = resolve_glass_tokens(&theme, None, VisualQualityMode::Balanced, false, false);
        std::hint::black_box(picker_panel(iced::widget::Space::new(), 220.0));
        std::hint::black_box(picker_panel_with_glass(iced::widget::Space::new(), 220.0, &tokens));
        std::hint::black_box(hairline_divider(Some(&tokens)));
        std::hint::black_box(hairline_divider(None));
    }
}
