use desktop_assets::assets::Icon;
use crate::tool_text_support::content_safe_font;
use crate::card_style::{
    bold_font, chat_secondary_muted_text_color, chat_secondary_subtle_text_color,
    chat_secondary_text_color, icon_svg,
};
use iced::widget::text::Wrapping;
use iced::widget::{Space, container, row, svg, text};
use iced::{Alignment, Color, Element, Length, Theme};

use super::canonical_tool_name;

pub use crate::tool_presentation::{
    ToolVisualState, ToolVisualTone, ToolVisual, tool_visual_state, tool_verb,
    tool_inline_summary, tool_inline_summary_unbounded,
};
pub use crate::tool_presentation::{localized_tool_inline_summary, localized_tool_inline_summary_unbounded};

#[cfg(test)]
pub fn tool_emoji(tool_name: &str) -> &'static str {
    let tool_name = canonical_tool_name(tool_name).to_ascii_lowercase();
    match tool_name.as_str() {
        "config" => "⚙️",
        "read" | "file_read" | "pdf_read" | "read_file" => "📖",
        "write" | "file_write" | "file_edit" | "notebook_edit" => "👁️",
        "apply_patch" => "📝",
        "lsp"
        | "codesearch"
        | "grep"
        | "glob"
        | "glob_search"
        | "content_search"
        | "searchcodebase"
        | "grep_search"
        | "file_search"
        | "semantic_search"
        | "web_search"
        | "github_repo"
        | "copilot_getnotebooksummary"
        | "vscode_listcodeusages" => "🔍",
        "bash" | "shell" => "⚡",
        "ls" | "list_dir" => "📁",
        "webfetch" | "web_fetch" | "http_request" | "fetch_webpage" => "🌐",
        "browser" | "browser_open" | "open_browser_page" => "🖥️",
        "skill" => "🎯",
        "task" => "📋",
        "question" => "❓",
        "screenshot" => "📸",
        "agenttool" | "agent" => "🛰️",
        "todowrite" | "todoread" => "✅",
        "schedule" | "cron_add" | "cron_list" | "cron_preview" | "cron_run" | "cron_runs"
        | "cron_update" | "cron_remove" => "⏰",
        "memory_store" | "memory_recall" | "memory_forget" => "🧠",
        "git_operations" | "git_diff" => "🔀",
        "view_image" => "🖼️",
        "get_errors" => "🧪",
        "get_changed_files" => "🔀",
        "process" => "💻",
        "workflow_node" => "🔁",
        _ => "🔧",
    }
}

pub fn tool_icon(tool_name: &str) -> Icon {
    let tool_name = canonical_tool_name(tool_name).to_ascii_lowercase();
    match tool_name.as_str() {
        "config" => Icon::Sliders,
        "read" | "file_read" | "pdf_read" | "read_file" => Icon::FileText,
        "write" | "file_write" | "file_edit" | "notebook_edit" => Icon::Pencil,
        "apply_patch" => Icon::Pencil,
        "lsp"
        | "codesearch"
        | "grep"
        | "glob"
        | "glob_search"
        | "content_search"
        | "searchcodebase"
        | "grep_search"
        | "file_search"
        | "semantic_search"
        | "web_search"
        | "github_repo"
        | "copilot_getnotebooksummary"
        | "vscode_listcodeusages" => Icon::Search,
        "bash" | "shell" | "process" => Icon::Terminal,
        "todowrite" | "todoread" => Icon::Clipboard,
        "ls" | "list_dir" => Icon::FolderOpen,
        "webfetch" | "web_fetch" | "http_request" | "fetch_webpage" => Icon::Globe,
        "browser" | "browser_open" | "open_browser_page" => Icon::Link,
        "skill" => Icon::Star,
        "task" => Icon::Clipboard,
        "question" => Icon::QuestionCircle,
        "agenttool" | "agent" => Icon::Robot,
        "mcp" | "list_mcp_resources" | "list_mcp_resource_templates" | "read_mcp_resource" => {
            Icon::Box
        }
        "screenshot" => Icon::Image,
        "get_errors" => Icon::Code,
        "schedule" | "cron_add" | "cron_list" | "cron_preview" | "cron_run" | "cron_runs"
        | "cron_update" | "cron_remove" => {
            Icon::Clock
        }
        "memory_store" | "memory_recall" | "memory_forget" => Icon::Box,
        "git_operations" | "git_diff" | "get_changed_files" => Icon::GitBranch,
        "view_image" => Icon::Image,
        "workflow_node" => Icon::Grid1x2,
        name if name.starts_with("mcp_") => Icon::Box,
        _ => Icon::Wrench,
    }
}

fn tool_icon_badge_size(_tool_name: &str) -> f32 {
    14.0
}

fn tool_icon_badge_color(theme: &Theme, is_compact_file_tool: bool, visual: ToolVisual) -> Color {
    if visual.state == ToolVisualState::Unknown && is_compact_file_tool {
        chat_secondary_subtle_text_color(theme)
    } else {
        visual.color(theme)
    }
}

pub fn tool_header_label(tool_name: &str) -> String {
    let verb = tool_verb(tool_name);
    verb.to_string()
}

pub fn tool_icon_badge<'a, Message: 'static>(tool_name: &str, visual: ToolVisual) -> Element<'a, Message> {
    let icon = icon_svg(tool_icon(tool_name))
        .width(Length::Fixed(tool_icon_badge_size(tool_name)))
        .height(Length::Fixed(tool_icon_badge_size(tool_name)))
        .style(move |theme: &Theme, _status| svg::Style {
            color: Some(tool_icon_badge_color(theme, false, visual)),
        });

    let optical_bottom = if matches!(tool_icon(tool_name), Icon::Star) { 2.0 } else { 0.0 };
    container(icon)
        .height(Length::Fixed(20.0))
        .padding(iced::Padding { top: 0.0, right: 3.0, bottom: optical_bottom, left: 0.0 })
        .align_y(iced::alignment::Vertical::Center)
        .into()
}

pub fn tool_header_title<'a, Message: 'static>(
    tool_name: &str,
    title: impl Into<String>,
    visual: ToolVisual,
) -> Element<'a, Message> {
    tool_header_title_with_badge(tool_icon_badge(tool_name, visual), title, visual)
}

fn tool_header_title_with_badge<'a, Message: 'static>(
    badge: Element<'a, Message>,
    title: impl Into<String>,
    visual: ToolVisual,
) -> Element<'a, Message> {
    let title = title.into().replace(['\r', '\n'], " ");
    row![
        badge,
        text(title).size(13).font(bold_font()).wrapping(Wrapping::None).style(
            move |theme: &Theme| iced::widget::text::Style {
                color: Some(if visual.state == ToolVisualState::Failed {
                    theme.extended_palette().danger.base.color
                } else {
                    chat_secondary_text_color(theme)
                }),
            }
        )
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .into()
}

pub fn tool_status_badge<'a, Message: 'static>(visual: ToolVisual) -> Element<'a, Message> {
    let icon = icon_svg(visual.icon)
        .width(Length::Fixed(11.0))
        .height(Length::Fixed(11.0))
        .style(move |theme: &Theme, _status| svg::Style { color: Some(visual.color(theme)) });

    container(icon)
        .width(Length::Fixed(16.0))
        .height(Length::Fixed(16.0))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .into()
}

pub fn tool_activity_header<'a, Message: 'static>(
    tool_name: &str,
    title: impl Into<String>,
    summary: impl Into<String>,
    visual: ToolVisual,
    action: Element<'a, Message>,
) -> iced::widget::Row<'a, Message> {
    tool_activity_header_with_badge(tool_icon_badge(tool_name, visual), title, summary, visual, action)
}

pub(super) fn tool_activity_header_with_badge<'a, Message: 'static>(
    badge: Element<'a, Message>,
    title: impl Into<String>,
    summary: impl Into<String>,
    visual: ToolVisual,
    action: Element<'a, Message>,
) -> iced::widget::Row<'a, Message> {
    let summary = summary.into().replace(['\r', '\n'], " ");
    let summary_view: Element<'a, Message> = if summary.trim().is_empty() {
        Space::new().width(Length::Shrink).into()
    } else {
        let font = content_safe_font(&summary, "JetBrains Mono");
        text(summary)
            .size(13)
            .font(font)
            .width(Length::Shrink)
            .wrapping(Wrapping::None)
            .style(|theme: &Theme| iced::widget::text::Style {
                color: Some(chat_secondary_muted_text_color(theme)),
            })
            .into()
    };

    row![
        tool_header_title_with_badge(badge, title, visual),
        summary_view,
        tool_status_badge(visual),
        action,
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill)
}

#[cfg(test)]
#[path = "tool_meta_tests.rs"]
mod tool_meta_tests;
