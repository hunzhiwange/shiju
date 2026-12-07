//! 任务看板面板样式集合，统一维护按钮、弹层和容器的视觉规则。

use iced::widget::{container, text, text_editor, text_input};
use iced::{Border, Theme};


use desktop_ui_controls::system_settings_common::{
    settings_muted_text_style, settings_panel_style,
    settings_text_editor_style,
    settings_text_input_style,
};

pub fn input_label<'a, Message: 'a>(label: &'a str) -> iced::Element<'a, Message> {
    text(label).size(12).style(settings_muted_text_style).into()
}

pub fn input_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    settings_text_input_style(theme, status)
}

pub fn editor_style(theme: &Theme, status: text_editor::Status) -> text_editor::Style {
    settings_text_editor_style(theme, status)
}

pub fn panel_container_style(theme: &Theme) -> container::Style {
    let mut style = settings_panel_style(theme);
    style.border.radius = Border { radius: 22.0.into(), ..style.border }.radius;
    style
}

#[cfg(test)]
#[path = "styles_tests.rs"]
mod styles_tests;
