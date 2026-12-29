use super::{EmptySessionInput, is_dark_theme, login_greeting};
use iced::{Color, Theme, theme::Palette};

#[test]
fn empty_session_preserves_optional_greeting() {
    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    let guest = EmptySessionInput::from_context(i18n, None, 10, None);
    let user = EmptySessionInput::from_context(i18n, Some("刘祥敏"), 14, None);
    assert_eq!(guest.greeting, None);
    assert_eq!(user.greeting.as_deref(), Some("下午好，刘祥敏"));
}

#[test]
fn login_greeting_uses_current_user_at_noon_boundary() {
    for hour in [0, 9, 11] {
        assert_eq!(login_greeting("刘祥敏", hour), "上午好，刘祥敏");
    }
    for hour in [12, 15, 23] {
        assert_eq!(login_greeting("李明", hour), "下午好，李明");
    }
}

#[test]
fn is_dark_theme_detects_dark_mode() {
    assert!(is_dark_theme(&Theme::Dark));
    assert!(!is_dark_theme(&Theme::Light));
}

#[test]
fn workspace_details_use_muted_text_in_both_themes() {
    for theme in [Theme::Light, Theme::Dark] {
        assert_eq!(
            super::context_text(&theme).color,
            Some(theme.palette().text.scale_alpha(0.72)),
        );
    }
}

#[test]
fn dark_theme_threshold_is_strictly_below_half_rgb_sum() {
    let at_threshold = Theme::custom(
        "threshold",
        Palette { background: Color::from_rgb(0.5, 0.5, 0.5), ..Palette::LIGHT },
    );
    let below_threshold = Theme::custom(
        "below-threshold",
        Palette { background: Color::from_rgb(0.49, 0.5, 0.5), ..Palette::LIGHT },
    );

    assert!(!is_dark_theme(&at_threshold));
    assert!(is_dark_theme(&below_threshold));
}
