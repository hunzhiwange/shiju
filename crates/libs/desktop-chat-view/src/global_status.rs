use std::cell::RefCell;
use std::sync::LazyLock;

use iced::widget::svg;
use iced::widget::{Space, container, row, text};
use iced::{Alignment, Element, Length, Theme};
use serde_json::Value;

use crate::tool_presentation::{ToolVisual, ToolVisualState, tool_inline_summary_unbounded, tool_verb, tool_visual_state};
use desktop_chat_tools::tools::tool_parse::{tool_input, tool_name_from_raw, tool_status};
use desktop_ui_controls::status_animation::activity_spinner;
use session_ui_types::{ChatMessage, ChatRole, TokenUsage};
use crate::presentation::{chat_secondary_subtle_text_color, icon_svg, truncate_chars};

pub const COMPACT_ACTIVITY_SLOT_SIZE: f32 = 18.0;
pub const COMPACT_ACTIVITY_ICON_SIZE: f32 = 14.0;
pub const COMPACT_ACTIVITY_TEXT_SIZE: f32 = 12.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatGlobalStatus {
    pub action: String,
    action_source: &'static str,
    verb: Option<&'static str>,
    summary_source: Option<(String, String)>,
    pub detail: String,
    visual: ToolVisual,
    is_thinking: bool,
}

thread_local! {
    static STATUS_MEMO: RefCell<Option<(StatusFingerprint, Option<ChatGlobalStatus>)>> =
        const { RefCell::new(None) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct StatusFingerprint {
    chat_len: usize,
    content_len: usize,
    tail_hash: u64,
    is_requesting: bool,
}

fn status_fingerprint(chat: &[ChatMessage], is_requesting: bool) -> StatusFingerprint {
    let last_assistant = chat.iter().rev().find(|message| message.role == ChatRole::Assistant);
    let content = last_assistant.map(|m| m.content.as_str()).unwrap_or("");
    let mut tail_start = content.len().saturating_sub(64);
    while tail_start < content.len() && !content.is_char_boundary(tail_start) {
        tail_start += 1;
    }
    let tail = &content[tail_start..];
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(tail, &mut hasher);
    StatusFingerprint {
        chat_len: chat.len(),
        content_len: content.len(),
        tail_hash: std::hash::Hasher::finish(&hasher),
        is_requesting,
    }
}

fn chat_global_status_memoized(
    chat: &[ChatMessage],
    is_requesting: bool,
) -> Option<ChatGlobalStatus> {
    let fingerprint = status_fingerprint(chat, is_requesting);
    STATUS_MEMO.with(|memo| {
        if let Some((cached_fp, cached_status)) = memo.borrow().as_ref()
            && *cached_fp == fingerprint
        {
            return cached_status.clone();
        }
        let status = chat_global_status(chat, is_requesting);
        *memo.borrow_mut() = Some((fingerprint, status.clone()));
        status
    })
}

pub fn chat_global_status(
    chat: &[ChatMessage],
    is_requesting: bool,
) -> Option<ChatGlobalStatus> {
    if !is_requesting {
        return None;
    }

    let Some(last_assistant) =
        chat.iter().rev().find(|message| message.role == ChatRole::Assistant)
    else {
        return None;
    };

    if let Some(raw_tool) = last_tool_block(&last_assistant.content)
        && let Some(status) = status_from_tool_raw(&raw_tool, is_requesting)
    {
        return Some(status);
    }

    let (thinks, _, _thinking_open) = crate::message_view::think::split_think(&last_assistant.content);
    if is_requesting && !thinks.is_empty() {
        return Some(ChatGlobalStatus {
            action: "思考中".to_string(),
            action_source: "思考中",
            verb: None,
            summary_source: None,
            detail: latest_think_detail(&thinks),
            visual: tool_visual_state("running"),
            is_thinking: true,
        });
    }

    None
}

pub fn chat_global_status_view<'a, Message: Clone + 'static>(
    chat: &[ChatMessage], is_requesting: bool, usage: &TokenUsage,
    locale: config_ui::DesktopLocale, frame: usize, elapsed_ms: u64,
) -> Element<'a, Message> {
    let Some(status) = chat_global_status_memoized(chat, is_requesting) else {
        let height = if is_requesting { GLOBAL_STATUS_HEIGHT } else { 0.0 };
        return Space::new().height(Length::Fixed(height)).into();
    };
    let i18n = desktop_i18n::I18n::new(locale);
    let action = match status.verb {
        Some(verb) => i18n
            .format(status.action_source, &[i18n.__(verb).into()])
            .expect("valid tool action template"),
        None => i18n.__(status.action_source).to_string(),
    };

    let activity_icon = activity_indicator(status.visual, status.is_thinking, frame);

    let detail = status
        .summary_source
        .as_ref()
        .and_then(|(tool, input)| {
            crate::tool_presentation::localized_tool_inline_summary_unbounded(
                i18n, tool, input,
            )
        })
        .unwrap_or(status.detail);
    let detail_line = single_line(&detail);
    let content = if detail_line.is_empty() { action } else { format!("{action} {detail_line}") };

    let mut meta_parts = Vec::new();
    meta_parts.push(desktop_i18n::chat::elapsed(
        desktop_i18n::I18n::new(locale),
        elapsed_ms / 1_000,
    ));
    if let Some(tokens) = tokens_label(usage) {
        meta_parts.push(tokens);
    }
    meta_parts.push(content);
    let meta_text = meta_parts.join(" · ");

    let meta_view = container(
        text(meta_text)
            .size(COMPACT_ACTIVITY_TEXT_SIZE)
            .height(COMPACT_ACTIVITY_SLOT_SIZE)
            .line_height(iced::widget::text::LineHeight::Absolute(iced::Pixels(COMPACT_ACTIVITY_SLOT_SIZE)))
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .wrapping(iced::widget::text::Wrapping::None)
            .style(|theme: &Theme| iced::widget::text::Style {
                color: Some(chat_secondary_subtle_text_color(theme)),
            }),
    )
    .width(Length::Fill)
    .clip(true);

    let line = row![activity_icon, meta_view]
        .spacing(5)
        .width(Length::Fill)
        .height(Length::Fixed(STATUS_ROW_HEIGHT))
        .align_y(Alignment::Center)
        .clip(true);

    container(line)
        .width(Length::Fill)
        .height(Length::Fixed(GLOBAL_STATUS_HEIGHT))
        .padding(iced::Padding { top: 4.0, right: 28.0, bottom: 6.0, left: 0.0 })
        .into()
}

const STATUS_ROW_HEIGHT: f32 = 44.0;
const GLOBAL_STATUS_HEIGHT: f32 = STATUS_ROW_HEIGHT + 10.0;

// Keep · ✢ ✳ ✶ ✻ ✽ centered independently of font fallback and glyph baselines.
static THINKING_ICONS: LazyLock<[svg::Handle; 6]> = LazyLock::new(|| {
    [
        r#"<circle cx="7" cy="7" r="1.5"/>"#,
        r#"<path d="M7 2V12M2 7H12" stroke="black" stroke-width="2" stroke-linecap="round"/>"#,
        r#"<path d="M7 1V13M1 7H13M3 3L11 11M3 11L11 3" stroke="black" stroke-width="1.5"/>"#,
        r#"<path d="M7 1L8 5.3L12.2 4L9 7L12.2 10L8 8.7L7 13L6 8.7L1.8 10L5 7L1.8 4L6 5.3Z"/>"#,
        r#"<path d="M7 2V12M2.67 4.5L11.33 9.5M2.67 9.5L11.33 4.5" stroke="black" stroke-width="2.6" stroke-linecap="round"/>"#,
        r#"<path d="M7 2V12M2 7H12M3.5 3.5L10.5 10.5M3.5 10.5L10.5 3.5" stroke="black" stroke-width="2.2" stroke-linecap="round"/>"#,
    ].map(|shape| {
        let source = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 14">{shape}</svg>"#);
        svg::Handle::from_memory(source.into_bytes())
    })
});

pub(crate) fn thinking_frame(frame: usize) -> usize {
    (frame / 2) % THINKING_ICONS.len()
}

pub fn compact_activity_geometry(_frame: usize) -> (f32, f32) {
    (COMPACT_ACTIVITY_SLOT_SIZE, COMPACT_ACTIVITY_ICON_SIZE)
}

fn activity_indicator<'a, Message: Clone + 'static>(
    visual: ToolVisual,
    is_thinking: bool,
    frame: usize,
) -> Element<'a, Message> {
    let (slot_size, icon_size) = compact_activity_geometry(frame);
    let indicator: Element<'a, Message> = if is_thinking {
        svg(THINKING_ICONS[thinking_frame(frame)].clone())
            .width(icon_size)
            .height(icon_size)
            .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) })
            .into()
    } else if visual.is_animated {
        activity_spinner(frame, icon_size)
            .style(move |theme: &Theme, _status| svg::Style { color: Some(visual.color(theme)) })
            .into()
    } else {
        icon_svg(visual.icon)
            .width(Length::Fixed(icon_size))
            .height(Length::Fixed(icon_size))
            .style(move |theme: &Theme, _status| svg::Style { color: Some(visual.color(theme)) })
            .into()
    };

    // Align the visible animation with the composer, excluding SVG whitespace.
    let inset = (slot_size - icon_size) / 2.0;
    let x = if is_thinking {
        -1.0
    } else if visual.is_animated {
        -icon_size / 10.0 // One unit of left padding in the spinner's 7 × 10 viewBox.
    } else {
        inset
    };
    iced::widget::pin(indicator)
        .width(slot_size)
        .height(slot_size)
        .x(x)
        // The visible text sits 1 px above the line box center.
        .y(if is_thinking { inset - 1.0 } else { inset })
        .into()
}

fn single_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
pub fn format_elapsed(secs: u64) -> String {
    if secs >= 60 { format!("{}分 {}秒", secs / 60, secs % 60) } else { format!("{}秒", secs) }
}

pub fn tokens_label(usage: &TokenUsage) -> Option<String> {
    let total =
        usage.input_tokens.max(0) + usage.output_tokens.max(0) + usage.reasoning_tokens.max(0);
    format_token_count(total, "tokens")
}

fn format_token_count(tokens: i64, suffix: &str) -> Option<String> {
    let tokens = tokens.max(0);
    if tokens <= 0 {
        return None;
    }
    if tokens >= 1000 {
        Some(format!("{:.1}k {}", tokens as f64 / 1000.0, suffix))
    } else {
        Some(format!("{} {}", tokens, suffix))
    }
}

fn status_from_tool_raw(raw: &str, is_requesting: bool) -> Option<ChatGlobalStatus> {
    let tool_name = tool_name_from_raw(raw)?;
    let (_, rest) = raw.split_once('\n')?;
    let value = serde_json::from_str::<Value>(rest.trim()).ok()?;
    let status = tool_status(&value);
    let input = tool_input(&value);
    let summary = tool_inline_summary_unbounded(&tool_name, input).unwrap_or_default();
    let verb = tool_verb(&tool_name);
    let detail = if summary.trim().is_empty() { tool_name.clone() } else { summary };

    let visual = if is_requesting && status.is_empty() {
        tool_visual_state("running")
    } else {
        tool_visual_state(status)
    };
    let action = match visual.state {
        ToolVisualState::Waiting => format!("等待{}", verb),
        ToolVisualState::Running => format!("正在{}", verb),
        ToolVisualState::Failed => format!("{}失败", verb),
        ToolVisualState::Cancelled => format!("{}已取消", verb),
        ToolVisualState::Completed | ToolVisualState::Unknown => return None,
    };

    let action_source = match visual.state {
        ToolVisualState::Waiting => "等待%s",
        ToolVisualState::Running => "正在%s",
        ToolVisualState::Failed => "%s失败",
        ToolVisualState::Cancelled => "%s已取消",
        ToolVisualState::Completed | ToolVisualState::Unknown => return None,
    };
    Some(ChatGlobalStatus {
        action,
        action_source,
        verb: Some(verb),
        summary_source: Some((tool_name, input.to_string())),
        detail,
        visual,
        is_thinking: false,
    })
}

fn latest_think_detail(thinks: &[String]) -> String {
    let text = thinks.last().map(String::as_str).unwrap_or_default();
    let mut lines = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.trim().is_empty())
        .collect::<Vec<_>>();

    if lines.is_empty() {
        return String::new();
    }

    if lines.len() > 2 {
        lines = lines.split_off(lines.len() - 2);
    }

    lines.into_iter().map(|line| truncate_chars(line.trim(), 92)).collect::<Vec<_>>().join("\n")
}

fn last_tool_block(raw: &str) -> Option<String> {
    let mut rest = raw;
    let mut last = None;
    while let Some(pos) = find_tool_start(rest) {
        let tool = &rest[pos..];
        let Some(consumed) = parse_tool_block(tool) else {
            break;
        };
        last = Some(tool[..consumed].to_string());
        rest = &tool[consumed..];
    }
    last
}

fn find_tool_start(s: &str) -> Option<usize> {
    if s.starts_with("tool ") && parse_tool_block(s).is_some() {
        return Some(0);
    }
    let mut search_from = 0usize;
    while let Some(pos_rel) = s[search_from..].find("\ntool ") {
        let pos = search_from + pos_rel + 1;
        if parse_tool_block(&s[pos..]).is_some() {
            return Some(pos);
        }
        search_from = pos + 1;
    }
    None
}

fn parse_tool_block(s: &str) -> Option<usize> {
    if !s.starts_with("tool ") {
        return None;
    }

    let line_end = s.find('\n')?;
    let mut idx = line_end + 1;
    let mut buf = String::new();

    for _ in 0..64 {
        if idx >= s.len() {
            break;
        }

        let next_end = s[idx..].find('\n').map(|offset| idx + offset).unwrap_or(s.len());
        let line = &s[idx..next_end];
        if !buf.is_empty() {
            buf.push('\n');
        }
        buf.push_str(line);

        if serde_json::from_str::<Value>(buf.trim()).is_ok() {
            return Some(if next_end < s.len() { next_end + 1 } else { next_end });
        }
        if next_end >= s.len() {
            break;
        }
        idx = next_end + 1;
    }

    None
}
