use iced::widget::{Space, button, container, mouse_area, row};
use iced::{Color, Element, Length, Theme};

use desktop_assets::assets::Icon;
use crate::card_input::{CardInput, Message};

use super::canonical_tool_name;
use super::tool_meta::{tool_activity_header, tool_visual_state};
use super::tool_parse::tool_status;
use crate::card_style::{
    eye_icon_button_style, eye_icon_svg_style, icon_svg, simplified_block_style,
    single_line_preview,
};

fn bash_block_style(theme: &Theme) -> iced::widget::container::Style {
    let mut style = simplified_block_style(theme);
    style.border.width = 0.0;
    style.border.color = Color::TRANSPARENT;
    style
}

const BASH_COMMAND_PREVIEW_MAX_CHARS: usize = 72;

pub(crate) fn bash_view_padding(tool_name: &str) -> iced::Padding {
    iced::Padding {
        top: 2.0,
        right: 6.0,
        bottom: 2.0,
        left: if tool_name == "bash" { 0.0 } else { 6.0 },
    }
}

pub(crate) fn bash_command_preview(i18n: desktop_i18n::I18n, command: &str) -> String {
    let preview = single_line_preview(command, BASH_COMMAND_PREVIEW_MAX_CHARS);
    if preview.is_empty() { i18n.__("运行命令").to_string() } else { preview }
}

pub fn tool_bash_view<'a>(
    app: &CardInput<'a>,
    msg_idx: usize,
    tool_idx: usize,
    visible: &str,
) -> Option<Element<'a, Message>> {
    tool_bash_activity(app, msg_idx, tool_idx, visible, false)
}

pub(super) fn tool_bash_activity<'a>(
    app: &CardInput<'a>,
    msg_idx: usize,
    tool_idx: usize,
    visible: &str,
    always_show_details: bool,
) -> Option<Element<'a, Message>> {
    let (first, rest) = visible.split_once('\n')?;
    let tool_name = canonical_tool_name(first.trim().strip_prefix("tool ")?.trim());

    if tool_name != "bash" {
        return None;
    }

    let v = serde_json::from_str::<serde_json::Value>(rest.trim()).ok()?;
    let visual = tool_visual_state(tool_status(&v));
    let input = v.get("input").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();

    let key = ((msg_idx as u64) << 32) | (tool_idx as u64);

    let cmd_line = if input.trim_start().starts_with('{') {
        serde_json::from_str::<serde_json::Value>(&input)
            .ok()
            .and_then(|vv| vv.get("command").and_then(|x| x.as_str()).map(|s| s.to_string()))
            .unwrap_or_default()
    } else {
        input.clone()
    };

    let cmd_title = bash_command_preview(app.i18n, &cmd_line);
    let detail_slot: Element<'a, Message> = if always_show_details || app.hovered == Some(key) {
        button(
            icon_svg(Icon::ChevronRight)
                .width(Length::Fixed(10.0))
                .height(Length::Fixed(10.0))
                .style(eye_icon_svg_style),
        )
        .padding([2, 4])
        .style(|theme: &Theme, status| eye_icon_button_style(theme, status))
        .on_press(Message::OpenToolDetail(msg_idx, tool_idx, visible.to_owned()))
        .into()
    } else {
        Space::new().width(Length::Fixed(22.0)).into()
    };
    let (inline_details, trailing_details) = if always_show_details {
        (Space::new().into(), Some(detail_slot))
    } else {
        (detail_slot, None)
    };
    let activity = tool_activity_header("bash", app.i18n.__("运行"), cmd_title, visual, inline_details);
    let head: Element<'a, Message> = if let Some(details) = trailing_details {
        row![container(activity).width(Length::Fill).clip(true), details]
            .align_y(iced::Alignment::Center)
            .into()
    } else {
        activity.into()
    };
    let head = container(head).width(Length::Fill);
    let head: Element<'a, Message> = if !always_show_details {
        mouse_area(head)
            .on_enter(Message::ToolHover(msg_idx, tool_idx))
            .on_exit(Message::ToolHoverLeave)
            .into()
    } else {
        head.into()
    };

    Some(
        container(head)
            .padding(bash_view_padding(tool_name))
            .width(Length::Fill)
            .style(bash_block_style)
            .into(),
    )
}

#[cfg(test)]
#[path = "bash_view_tests.rs"]
mod tests;
