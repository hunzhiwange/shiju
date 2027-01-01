#[cfg(not(target_arch = "wasm32"))]
#[test]
fn is_dark_theme_detects_dark_and_light_palettes() {
    assert!(super::is_dark_theme(&iced::Theme::Dark));
    assert!(!super::is_dark_theme(&iced::Theme::Light));
}

#[test]
fn status_bar_glass_style_uses_hairline_border_and_muted_text_across_themes() {
    use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};
    use iced::{Shadow, Theme};

    for theme in [Theme::Dark, Theme::Light] {
        for mode in [
            VisualQualityMode::Ultra,
            VisualQualityMode::Balanced,
            VisualQualityMode::ReducedTransparency,
        ] {
            let tokens = resolve_glass_tokens(&theme, None, mode, false, false);
            let style = super::status_bar_glass_style(&tokens);

            assert_eq!(style.border.width, 1.0);
            assert_eq!(style.border.color, tokens.hairline);
            assert_eq!(style.border.radius.top_left, 0.0);
            assert_eq!(style.text_color, Some(tokens.text_muted));
            assert_eq!(style.shadow, Shadow::default());
            assert!(style.background.is_some());
        }
    }
}

#[test]
fn notification_button_with_glass_builds_for_idle_and_alert_counts() {
    use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};
    use iced::Theme;

    for theme in [Theme::Dark, Theme::Light] {
        let tokens = resolve_glass_tokens(&theme, None, VisualQualityMode::Balanced, false, false);
        std::hint::black_box(super::notification_button_with_glass(0, Some(&tokens)));
        std::hint::black_box(super::notification_button_with_glass(3, Some(&tokens)));
    }
}
