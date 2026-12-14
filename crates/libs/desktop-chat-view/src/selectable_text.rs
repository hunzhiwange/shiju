use session_ui_types::ChatRole;

use desktop_chat_tools::text_safety::is_safe_for_text_editor;

const SESSION_CONTROL_OPEN: &str = "<session_control_selection>";
const SESSION_CONTROL_CLOSE: &str = "</session_control_selection>";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectableTextPolicy {
    SelectableEditor,
    SegmentedSelectableEditor,
    PreviewWithCopyFallback,
}

pub fn selectable_text_policy(content: &str, should_segment: bool) -> SelectableTextPolicy {
    if !is_safe_for_text_editor(content) {
        return SelectableTextPolicy::PreviewWithCopyFallback;
    }

    if should_segment {
        SelectableTextPolicy::SegmentedSelectableEditor
    } else {
        SelectableTextPolicy::SelectableEditor
    }
}

pub use crate::text_safety::read_only_editor_content;

fn strip_session_control_selection(raw: &str) -> String {
    let Some(open_start) = raw.find(SESSION_CONTROL_OPEN) else {
        return raw.to_string();
    };
    let content_start = open_start + SESSION_CONTROL_OPEN.len();
    let Some(close_offset) = raw[content_start..].find(SESSION_CONTROL_CLOSE) else {
        return raw.to_string();
    };
    let close_start = content_start + close_offset;
    let close_end = close_start + SESSION_CONTROL_CLOSE.len();

    let mut cleaned = String::with_capacity(raw.len().saturating_sub(close_end - open_start));
    cleaned.push_str(&raw[..open_start]);
    cleaned.push_str(&raw[close_end..]);
    cleaned.trim().to_string()
}

pub fn visible_editor_text_for_message(
    role: ChatRole,
    content: &str,
    assistant_visible: &str,
    tool_display_text: &str,
) -> String {
    let raw = visible_editor_source(role, content, assistant_visible, tool_display_text);
    strip_session_control_selection(raw)
}

pub fn visible_editor_source<'a>(
    role: ChatRole,
    content: &'a str,
    assistant_visible: &'a str,
    tool_display_text: &'a str,
) -> &'a str {
    match role {
        ChatRole::Assistant => assistant_visible,
        ChatRole::Tool => tool_display_text,
        ChatRole::User | ChatRole::System | ChatRole::Developer => content,
    }
}
