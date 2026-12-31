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

use std::borrow::Cow;
use std::sync::Arc;

use iced::widget::{Space, button, column, container, mouse_area};
use iced::{Element, Length, Theme};

use super::files_input::FilesInput;
use crate::card_input::{Message, open_tool_detail_from_arc};
use crate::card_style::{
    eye_icon_button_style, eye_icon_svg_style, icon_svg, simplified_block_style,
};
use desktop_assets::assets::Icon;

use super::tool_meta::{tool_activity_header, tool_verb, tool_visual_state};
use super::tool_permission::tool_permission_target_summary;
use super::tool_permission_state;
use super::tool_renderer::{ParsedToolPayload, parsed_tool_payload};

struct FilesViewContext<'a, 'b> {
    app: FilesInput<'a>,
    msg_idx: usize,
    tool_idx: usize,
    visible: Cow<'b, str>,
    tool_name: Cow<'b, str>,
    error_text: Option<Cow<'b, str>>,
    input: Cow<'b, str>,
    output: Cow<'b, str>,
    parsed: Option<Arc<ParsedToolPayload>>,
    verb: &'static str,
    is_error: bool,
    is_running: bool,
    is_edit_like: bool,
    read_range: Option<Cow<'b, str>>,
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
    let parsed = parsed_tool_payload(visible)?;
    let tool_name = parsed.canonical_name.as_ref();
    if tool_name.is_empty() {
        return None;
    }
    let v = parsed.value.as_ref()?;
    let input = parsed.raw_input();

    if parse::should_skip_files_view_parsed(tool_name, parsed.is_git_diff_operation) {
        return None;
    }

    let raw_status = parsed.raw_status();
    let is_error = matches!(raw_status, "error" | "failed" | "denied");
    let is_running = matches!(raw_status, "waiting" | "queued" | "running");
    let output = parsed.output_text.as_ref();
    let (changes_by_path, items) = parse::parse_output_files_with_input(
        app.project_path,
        tool_name,
        input,
        parsed.parsed_input_json.as_ref(),
        output,
        v,
    );
    let is_edit_like = parse::is_edit_like_tool(tool_name);

    if items.is_empty() && !is_edit_like && !parse::is_search_tool(tool_name) {
        return None;
    }
    let render_state =
        parse::build_file_list_state(items, parse::is_search_tool(tool_name), app.filter, 100);
    let view_ctx = FilesViewContext {
        app: app.clone(),
        msg_idx,
        tool_idx,
        visible: Cow::Borrowed(visible),
        tool_name: Cow::Borrowed(tool_name),
        error_text: parsed.error_text.as_deref().map(Cow::Borrowed),
        input: Cow::Borrowed(input),
        output: Cow::Borrowed(output),
        parsed: Some(Arc::clone(&parsed)),
        verb: tool_verb(tool_name),
        is_error,
        is_running,
        is_edit_like,
        read_range: parsed.read_range.as_deref().map(Cow::Borrowed),
    };

    let list_column = list_ui::build_file_list_column(
        app,
        &render_state,
        &view_ctx,
        &changes_by_path,
        render_diff,
    );

    if matches!(tool_name, "write" | "file_write" | "file_edit" | "notebook_edit") {
        let permission_state = tool_permission_state(tool_name, v);
        let title = write_view::write_tool_title(
            app.i18n,
            view_ctx.verb,
            view_ctx.is_running,
            permission_state,
            view_ctx.is_error,
        );
        let summary = tool_permission_target_summary(tool_name, v)
            .or_else(|| write_view::write_tool_summary(app.i18n, &render_state))
            .unwrap_or_default();
        let key = ((msg_idx as u64) << 32) | tool_idx as u64;
        let detail_slot: Element<'a, Message<Host>> = if app.hovered == Some(key) {
            button(
                icon_svg(Icon::ChevronRight)
                    .width(Length::Fixed(10.0))
                    .height(Length::Fixed(10.0))
                    .style(eye_icon_svg_style),
            )
            .padding([2, 4])
            .style(|theme: &Theme, status| eye_icon_button_style(theme, status))
            .on_press_with(open_tool_detail_from_arc(msg_idx, tool_idx, Arc::clone(&parsed.raw)))
            .into()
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
