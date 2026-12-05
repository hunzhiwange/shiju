//! 系统设置页面复用的通用控件、样式与辅助能力。

use iced::Theme;

pub fn is_dark_theme(theme: &Theme) -> bool {
    theme.extended_palette().is_dark
}
