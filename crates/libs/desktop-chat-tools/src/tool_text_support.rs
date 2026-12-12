use iced::widget::text::Wrapping;
use iced::widget::{container, text, text_editor};
use iced::{Background, Border, Color, Element, Length, Theme, highlighter};

use desktop_ui_controls::text_editor_scroll_panel::pass_wheel_to_parent;
use std::collections::HashMap;


use crate::text_layout::truncate_lines_middle;

#[derive(Clone, Copy)]
pub enum ToolTextTarget {
    SpecialMessageText { msg_idx: usize, text_idx: usize },
    ToolCardText { msg_idx: usize, tool_idx: usize, text_idx: usize },
}

pub fn tool_text_key(msg_idx: usize, tool_idx: usize, text_idx: usize) -> u128 {
    ((msg_idx as u128) << 64) | ((tool_idx as u128) << 32) | (text_idx as u128)
}

fn is_dark_theme(theme: &Theme) -> bool {
    theme.palette().background.r + theme.palette().background.g + theme.palette().background.b < 1.5
}

fn selected_text(content: &text_editor::Content) -> Option<String> {
    content.selection().filter(|selection| !selection.is_empty())
}

pub fn message_target_from_context(target: u64) -> (usize, Option<usize>) {
    let msg_idx = (target >> 32) as usize;
    let sub_idx = (target & 0xFFFF_FFFF) as usize;

    if sub_idx == 0 { (msg_idx, None) } else { (msg_idx, Some(sub_idx - 1)) }
}

pub fn chat_text_line_height() -> iced::widget::text::LineHeight {
    iced::widget::text::LineHeight::Relative(1.52)
}

pub fn chat_text_font_name() -> &'static str {
    desktop_assets::fonts::ui_font_name()
}

pub fn chat_text_font() -> iced::Font {
    iced::Font::with_name(chat_text_font_name())
}

pub fn content_safe_font(content: &str, preferred_font_name: &'static str) -> iced::Font {
    if content.is_ascii() { iced::Font::with_name(preferred_font_name) } else { chat_text_font() }
}

pub use desktop_ui_controls::selectable_text::chat_text_selection_color;

pub fn read_only_text_style(theme: &Theme, value: Color) -> iced::widget::text_editor::Style {
    iced::widget::text_editor::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 0.0.into() },
        value,
        selection: chat_text_selection_color(theme),
        placeholder: value.scale_alpha(0.7),
    }
}

pub fn selected_chat_text_for_message(app: &ToolTextState<'_>, msg_idx: usize) -> Option<String> {
    app.markdown_selection.filter(|(idx, _)| *idx == msg_idx)
        .map(|(_, text)| text.to_string())
        .or_else(|| selected_markdown_text_for_message(app, msg_idx))
        .or_else(|| app.chat_message_editors.get(msg_idx).and_then(selected_text))
        .or_else(|| {
            app.chat_special_text_editors
                .iter()
                .filter(|(key, _)| ((**key) >> 32) as usize == msg_idx)
                .find_map(|(_, content)| selected_text(content))
        })
        .or_else(|| {
            app.chat_tool_text_editors
                .iter()
                .filter(|(key, _)| ((**key) >> 64) as usize == msg_idx)
                .find_map(|(_, content)| selected_text(content))
        })
        .or_else(|| {
            app.chat_think_editors
                .iter()
                .filter(|(key, _)| ((**key) >> 32) as usize == msg_idx)
                .find_map(|(_, content)| selected_text(content))
        })
}

fn selected_markdown_text_for_message(app: &ToolTextState<'_>, msg_idx: usize) -> Option<String> {
    let mut selections: Vec<(u128, String)> = app
        .chat_markdown_block_editors
        .iter()
        .filter(|(key, _)| ((**key) >> 64) as usize == msg_idx)
        .filter_map(|(key, content)| selected_text(content).map(|text| (*key, text)))
        .collect();
    selections.sort_unstable_by_key(|(key, _)| *key);

    if selections.is_empty() {
        None
    } else {
        Some(selections.into_iter().map(|(_, text)| text).collect::<Vec<_>>().join("\n\n"))
    }
}

pub fn selected_chat_text_for_tool(app: &ToolTextState<'_>, msg_idx: usize, tool_idx: usize) -> Option<String> {
    app.chat_tool_text_editors
        .iter()
        .filter(|(key, _)| {
            ((**key) >> 64) as usize == msg_idx && (((**key) >> 32) as u32) as usize == tool_idx
        })
        .find_map(|(_, content)| selected_text(content))
}

pub fn selected_chat_text_for_target(app: &ToolTextState<'_>, target: u64) -> Option<String> {
    let (msg_idx, sub_idx) = message_target_from_context(target);

    match sub_idx {
        Some(tool_idx) => selected_chat_text_for_tool(app, msg_idx, tool_idx),
        None => selected_chat_text_for_message(app, msg_idx),
    }
}

pub fn tool_text_style(
    theme: &Theme,
    _status: text_editor::Status,
) -> iced::widget::text_editor::Style {
    tool_text_style_with_danger(theme, _status, false)
}

pub fn tool_text_style_with_danger(
    theme: &Theme,
    _status: text_editor::Status,
    danger: bool,
) -> iced::widget::text_editor::Style {
    let value = theme.palette().text;
    let value = if danger { theme.extended_palette().danger.base.color } else { value };
    read_only_text_style(theme, value)
}

pub const READ_ONLY_EDITOR_MAX_HEIGHT: f32 = 1_000_000.0;
const PREVIEW_MAX_LINES: usize = 120;
const PREVIEW_MAX_LINE_CHARS: usize = 500;

pub use crate::text_safety::is_safe_for_text_editor;

fn preview_text<'a>(
    content: &str,
    font_name: &'static str,
    size: f32,
    color: Color,
) -> Element<'a, Message> {
    let preview = truncate_lines_middle(content, PREVIEW_MAX_LINES, PREVIEW_MAX_LINE_CHARS);
    let font = content_safe_font(&preview, font_name);

    container(
        text(preview)
            .size(size)
            .font(font)
            .line_height(chat_text_line_height())
            .wrapping(Wrapping::Word)
            .style(move |_theme| iced::widget::text::Style { color: Some(color) }),
    )
    .width(Length::Fill)
    .into()
}

pub fn tool_text_editor<'a>(
    app: &ToolTextState<'a>,
    target: ToolTextTarget,
    font_name: &'static str,
    size: f32,
    enable_highlight: bool,
    danger: bool,
) -> Option<Element<'a, Message>> {
    match target {
        ToolTextTarget::SpecialMessageText { msg_idx, text_idx } => {
            let editor_content = app
                .chat_special_text_editors
                .get(&(((msg_idx as u64) << 32) | (text_idx as u64)))?;
            let content_text = editor_content.text();
            let font = content_safe_font(&content_text, font_name);

            if !is_safe_for_text_editor(&content_text)
            {
                let theme = app.theme.clone();
                let color = if danger {
                    theme.extended_palette().danger.base.color
                } else {
                    theme.palette().text
                };
                return Some(preview_text(&content_text, font_name, size, color));
            }

            let editor = text_editor(editor_content)
                .on_action(move |a| {
                    Message::SpecialTextEditorAction(
                        msg_idx, text_idx, a,
                    )
                })
                .size(size)
                .line_height(chat_text_line_height())
                .padding(0)
                .height(Length::Shrink)
                .max_height(READ_ONLY_EDITOR_MAX_HEIGHT)
                .font(font)
                .style(move |theme, status| tool_text_style_with_danger(theme, status, danger));

            Some(if enable_highlight {
                let highlight_theme = if is_dark_theme(&app.theme.clone()) {
                    highlighter::Theme::Base16Ocean
                } else {
                    highlighter::Theme::InspiredGitHub
                };
                container(pass_wheel_to_parent(editor.highlight("markdown", highlight_theme)))
                    .width(Length::Fill)
                    .into()
            } else {
                container(pass_wheel_to_parent(editor)).width(Length::Fill).into()
            })
        }
        ToolTextTarget::ToolCardText { msg_idx, tool_idx, text_idx } => {
            let editor_content =
                app.chat_tool_text_editors.get(&tool_text_key(msg_idx, tool_idx, text_idx))?;
            let content_text = editor_content.text();
            let font = content_safe_font(&content_text, font_name);

            if !is_safe_for_text_editor(&content_text)
            {
                let theme = app.theme.clone();
                let color = if danger {
                    theme.extended_palette().danger.base.color
                } else {
                    theme.palette().text
                };
                return Some(preview_text(&content_text, font_name, size, color));
            }

            let editor = text_editor(editor_content)
                .on_action(move |a| {
                    Message::ToolTextEditorAction(
                        msg_idx, tool_idx, text_idx, a,
                    )
                })
                .size(size)
                .line_height(chat_text_line_height())
                .padding(0)
                .height(Length::Shrink)
                .max_height(READ_ONLY_EDITOR_MAX_HEIGHT)
                .font(font)
                .style(move |theme, status| tool_text_style_with_danger(theme, status, danger));

            Some(if enable_highlight {
                let highlight_theme = if is_dark_theme(&app.theme.clone()) {
                    highlighter::Theme::Base16Ocean
                } else {
                    highlighter::Theme::InspiredGitHub
                };
                container(pass_wheel_to_parent(editor.highlight("markdown", highlight_theme)))
                    .width(Length::Fill)
                    .into()
            } else {
                container(pass_wheel_to_parent(editor)).width(Length::Fill).into()
            })
        }
    }
}

pub fn tool_inline_text_editor<'a, F>(
    app: &ToolTextState<'a>,
    target: ToolTextTarget,
    font_name: &'static str,
    size: f32,
    color_fn: F,
) -> Option<Element<'a, Message>>
where
    F: Fn(&Theme) -> Color + Copy + 'a,
{
    match target {
        ToolTextTarget::SpecialMessageText { msg_idx, text_idx } => {
            let editor_content = app
                .chat_special_text_editors
                .get(&(((msg_idx as u64) << 32) | (text_idx as u64)))?;
            let content_text = editor_content.text();

            if !is_safe_for_text_editor(&content_text)
            {
                let theme = app.theme.clone();
                return Some(preview_text(&content_text, font_name, size, color_fn(&theme)));
            }

            let font = content_safe_font(&content_text, font_name);
            let inline_text = text(content_text)
                .size(size)
                .font(font)
                .wrapping(Wrapping::None)
                .style(move |theme| iced::widget::text::Style { color: Some(color_fn(theme)) });

            Some(container(inline_text).width(Length::Shrink).into())
        }
        ToolTextTarget::ToolCardText { msg_idx, tool_idx, text_idx } => {
            let editor_content =
                app.chat_tool_text_editors.get(&tool_text_key(msg_idx, tool_idx, text_idx))?;
            let content_text = editor_content.text();

            if !is_safe_for_text_editor(&content_text)
            {
                let theme = app.theme.clone();
                return Some(preview_text(&content_text, font_name, size, color_fn(&theme)));
            }

            let font = content_safe_font(&content_text, font_name);
            let inline_text = text(content_text)
                .size(size)
                .font(font)
                .wrapping(Wrapping::None)
                .style(move |theme| iced::widget::text::Style { color: Some(color_fn(theme)) });

            Some(container(inline_text).width(Length::Shrink).into())
        }
    }
}

#[derive(Clone)]
pub struct ToolTextState<'a> {
    pub chat_message_editors: &'a [text_editor::Content],
    pub chat_special_text_editors: &'a HashMap<u64, text_editor::Content>,
    pub chat_tool_text_editors: &'a HashMap<u128, text_editor::Content>,
    pub chat_think_editors: &'a HashMap<u64, text_editor::Content>,
    pub chat_markdown_block_editors: &'a HashMap<u128, text_editor::Content>,
    pub markdown_selection: Option<(usize, &'a str)>,
    pub theme: Theme,
}
#[derive(Debug, Clone)]
pub enum Message {
    SpecialTextEditorAction(usize, usize, text_editor::Action),
    ToolTextEditorAction(usize, usize, usize, text_editor::Action),
}
