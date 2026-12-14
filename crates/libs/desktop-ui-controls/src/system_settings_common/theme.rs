use iced::Theme;

pub fn is_dark_theme(theme: &Theme) -> bool {
    theme.extended_palette().is_dark
}
