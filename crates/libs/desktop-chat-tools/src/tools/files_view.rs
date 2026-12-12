mod common_view;
mod list_ui;
pub mod parse;
#[cfg(test)]
mod parse_tests;
mod write_view;

#[cfg(test)]
mod common_view_tests;
#[cfg(test)]
mod list_ui_tests;
#[cfg(test)]
mod write_view_tests;

use iced::widget::{Space, button, column, container, mouse_area};
use iced::{Element, Length, Theme};

use desktop_assets::assets::Icon;
use crate::card_style::{
    eye_icon_button_style, eye_icon_svg_style, icon_svg, simplified_block_style,
};
use super::files_input::FilesInput;
use crate::card_input::Message;

use super::tool_meta::{tool_activity_header, tool_verb, tool_visual_state};
use super::tool_parse::{tool_error_text, tool_input, tool_output_text, tool_status};
use super::{canonical_tool_name, tool_permission_state};
use super::tool_permission::tool_permission_target_summary;

struct FilesViewContext<'a> {
    app: FilesInput<'a>,
    msg_idx: usize,
    tool_idx: usize,
    visible: String,
    tool_name: String,
    error_text: Option<String>,
    input: String,
    output: String,
    verb: &'static str,
    is_error: bool,
    is_running: bool,
    is_edit_like: bool,
    read_range: Option<String>,
}

pub struct FileListState {
    pub items_for_display: Vec<(String, String)>,
    pub total_items: usize,
    pub display_count: usize,
    pub truncated_middle: bool,
    pub middle_omitted: usize,
    pub tail_omitted: usize,
    pub filter_query: String,
    pub is_empty_filtered: bool,
    pub max_items: usize,
    pub is_search: bool,
}


pub fn tool_files_view<'a, Host: Clone + 'static>(
    app: &FilesInput<'a>,
    msg_idx: usize,
    tool_idx: usize,
    visible: &str,
    render_diff: &impl Fn(String, Option<String>, String, String) -> Element<'a, Host>,
) -> Option<Element<'a, Message<Host>>> {
    let (first, rest) = visible.split_once('\n')?;
    let tool_name = canonical_tool_name(first.trim().strip_prefix("tool ")?.trim());
    if tool_name.is_empty() {
        return None;
    }
    let v = serde_json::from_str::<serde_json::Value>(rest.trim()).ok()?;
    let input = tool_input(&v);

    if parse::should_skip_files_view(tool_name, input) {
        return None;
    }

    let raw_status = tool_status(&v);
    let is_error = matches!(raw_status, "error" | "failed" | "denied");
    let is_running = matches!(raw_status, "waiting" | "queued" | "running");
    let output = tool_output_text(&v).unwrap_or_default();
    let error_text = tool_error_text(&v);
    let (changes_by_path, items) = parse::parse_output_files(app.project_path, tool_name, input, &output, &v);
    let is_edit_like = parse::is_edit_like_tool(tool_name);

    if items.is_empty() && !is_edit_like && !parse::is_search_tool(tool_name) {
        return None;
    }
    let render_state = parse::build_file_list_state(
        items,
        parse::is_search_tool(tool_name),
        app.filter,
        100,
    );
    let view_ctx = FilesViewContext {
        app: app.clone(),
        msg_idx,
        tool_idx,
        visible: visible.to_string(),
        tool_name: tool_name.to_string(),
        error_text,
        input: input.to_string(),
        output: output.to_string(),
        verb: tool_verb(tool_name),
        is_error,
        is_running,
        is_edit_like,
        read_range: parse::parse_read_range(tool_name, input),
    };

    let list_column =
        list_ui::build_file_list_column(app, &render_state, &view_ctx, &changes_by_path, render_diff);

    if matches!(tool_name, "write" | "file_write" | "file_edit" | "notebook_edit") {
        let permission_state = tool_permission_state(tool_name, &v);
        let title = write_view::write_tool_title(
            app.i18n,
            view_ctx.verb,
            view_ctx.is_running,
            permission_state,
            view_ctx.is_error,
        );
        let summary = tool_permission_target_summary(tool_name, &v)
            .or_else(|| {
                write_view::write_tool_summary(
                    app.i18n,
                    &render_state,
                )
            })
            .unwrap_or_default();
        let key = ((msg_idx as u64) << 32) | tool_idx as u64;
        let detail_btn = button(
            icon_svg(Icon::ChevronRight)
                .width(Length::Fixed(10.0))
                .height(Length::Fixed(10.0))
                .style(eye_icon_svg_style),
        )
        .padding([2, 4])
        .style(|theme: &Theme, status| eye_icon_button_style(theme, status))
        .on_press(Message::OpenToolDetail(
            msg_idx,
            tool_idx,
            visible.to_string(),
        ));
        let detail_slot: Element<'a, Message<Host>> = if app.hovered == Some(key) {
            detail_btn.into()
        } else {
            Space::new().width(Length::Fixed(22.0)).into()
        };
        let head = tool_activity_header(
            tool_name,
            title,
            summary,
            tool_visual_state(raw_status),
            detail_slot,
        );
        let body = write_view::build_write_tool_view(&view_ctx, &render_state, list_column);
        return Some(
            mouse_area(
                container(column![head, body].spacing(8))
                    .padding([2, 6])
                    .width(Length::Fill)
                    .style(simplified_block_style),
            )
            .on_enter(Message::ToolHover(msg_idx, tool_idx))
            .on_exit(Message::ToolHoverLeave)
            .into(),
        );
    }

    Some(common_view::build_common_tool_view(&view_ctx, &render_state, list_column))
}
