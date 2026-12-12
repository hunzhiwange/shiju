pub const SETTINGS_LABEL_WIDTH: f32 = 232.0;
pub const SETTINGS_CONTROL_TEXT_SIZE: f32 = 14.0;
pub const SETTINGS_CONTROL_HEIGHT: f32 = 38.0;
pub const SETTINGS_CONTROL_PADDING: [f32; 2] =
    [(SETTINGS_CONTROL_HEIGHT - SETTINGS_CONTROL_TEXT_SIZE * 1.3) / 2.0, 14.0];

pub fn settings_field_label(label: &str) -> iced::widget::Text<'_> {
    iced::widget::text(label).size(15)
}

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
