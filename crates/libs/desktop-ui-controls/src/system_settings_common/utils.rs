//! 系统设置页面复用的通用控件、样式与辅助能力。

pub const SETTINGS_LABEL_WIDTH: f32 = 232.0;
/// `SETTINGS_CONTROL_TEXT_SIZE` 常量，用于表达本模块对该领域对象的建模。
///
/// 该定义保持在当前模块职责内，调用方应通过显式字段、变体或别名理解其语义。
pub const SETTINGS_CONTROL_TEXT_SIZE: f32 = 14.0;
pub const SETTINGS_CONTROL_HEIGHT: f32 = 38.0;
/// Iced 单行输入框的默认行高为字号的 1.3 倍，剩余高度均分给上下内边距。
pub const SETTINGS_CONTROL_PADDING: [f32; 2] =
    [(SETTINGS_CONTROL_HEIGHT - SETTINGS_CONTROL_TEXT_SIZE * 1.3) / 2.0, 14.0];

/// 设置行使用默认字体，支持中英文混排及换行。
pub fn settings_field_label(label: &str) -> iced::widget::Text<'_> {
    iced::widget::text(label).size(15)
}

/// 与常规设置行使用相同尺寸和主题的开关。
pub fn settings_toggle<'a, Message: 'a>(checked: bool) -> iced::widget::Toggler<'a, Message> {
    iced::widget::toggler(checked).size(22).style(super::styles::settings_toggle_style)
}

pub fn url_encode(s: &str) -> String {
    let mut result = String::with_capacity(s.len() * 3);
    for b in s.as_bytes() {
        match *b as char {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' | '~' => result.push(*b as char),
            _ => result.push_str(&format!("%{:02X}", *b)),
        }
    }
    result
}

pub fn bool_support_label(v: bool) -> &'static str {
    if v { "支持" } else { "不支持" }
}

pub fn format_context_limit(v: u64) -> String {
    if v >= 1024 && v.is_multiple_of(1024) {
        return format!("{}K", v / 1024);
    }
    if v >= 1000 && v.is_multiple_of(1000) {
        return format!("{}K", v / 1000);
    }
    v.to_string()
}
