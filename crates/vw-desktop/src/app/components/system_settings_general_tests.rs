use super::*;
#[test]
fn selection_helpers_preserve_shell_and_terminal_theme() {
    for shell in Shell::all() {
        match terminal_shell_selected(shell) {
            Message::Terminal(terminal) => match *terminal {
                message::TerminalMessage::ShellSelected(selected) => assert_eq!(selected, shell),
                other => panic!("unexpected shell message: {other:?}"),
            },
            other => panic!("unexpected shell message: {other:?}"),
        }
    }

    match terminal_theme_selected(TerminalTheme::System) {
        Message::Terminal(terminal) => match *terminal {
            message::TerminalMessage::ThemeSelected(theme) => {
                assert_eq!(theme, TerminalTheme::System);
            }
            other => panic!("unexpected terminal theme message: {other:?}"),
        },
        other => panic!("unexpected terminal theme message: {other:?}"),
    }
}

#[test]
fn terminal_font_helper_preserves_empty_and_named_families() {
    for font_family in ["", "JetBrains Mono", "自定义字体"] {
        match terminal_font_selected(font_family.to_string()) {
            Message::Terminal(terminal) => match *terminal {
                message::TerminalMessage::FontSelected(selected) => {
                    assert_eq!(selected, font_family);
                }
                other => panic!("unexpected terminal font message: {other:?}"),
            },
            other => panic!("unexpected terminal font message: {other:?}"),
        }
    }
}

#[test]
fn timezone_helper_preserves_supported_iana_timezone() {
    match timezone_selected("America/New_York".to_string()) {
        Message::Settings(settings) => match *settings {
            message::SettingsMessage::General(message::GeneralSettingsMessage::TimezoneSelected(
                timezone,
            )) => assert_eq!(timezone, "America/New_York"),
            other => panic!("unexpected timezone message: {other:?}"),
        },
        other => panic!("unexpected timezone message: {other:?}"),
    }
}

#[test]
fn font_size_helper_preserves_slider_boundaries_and_fraction() {
    for font_size in [10.0, 13.5, 18.0] {
        match terminal_font_size_changed(font_size) {
            Message::Terminal(terminal) => match *terminal {
                message::TerminalMessage::FontSizePreview(selected) => {
                    assert_eq!(selected, font_size);
                }
                other => panic!("unexpected terminal font size message: {other:?}"),
            },
            other => panic!("unexpected terminal font size message: {other:?}"),
        }
    }
}
