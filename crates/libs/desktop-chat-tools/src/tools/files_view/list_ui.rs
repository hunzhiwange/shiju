use iced::widget::svg;
use iced::widget::{Space, button, column, container, mouse_area, row, text};
use iced::{Alignment, Border, Color, Element, Length, Theme, mouse};
use std::collections::HashMap;
use std::sync::Arc;

use crate::card_input::Message;
use crate::card_style::{bold_font, icon_svg};
use crate::path::resolve_path;
use crate::tools::files_input::FilesInput;
use desktop_assets::assets::Icon;

use super::super::diff_utils::file_preview;
use super::super::file_link::{file_name_link, file_name_only};

use super::super::tool_parse::tool_input_path;
use super::super::types::ChangeFile;

const EDIT_TOGGLE_SLOT_WIDTH: f32 = 18.0;

pub(super) fn build_file_list_column<'a, Host: Clone + 'static>(
    app: &FilesInput<'a>,
    render_state: &super::FileListState,
    view_ctx: &super::FilesViewContext<'a, '_>,
    changes_by_path: &HashMap<String, ChangeFile>,
    render_diff: &impl Fn(String, Option<String>, String, String) -> Element<'a, Host>,
) -> iced::widget::Column<'a, Message<Host>> {
    let mut column_view = column![].spacing(2);

    for (index, (display, abs)) in render_state.items_for_display.iter().enumerate() {
        if render_state.truncated_middle && index == (render_state.max_items / 2) {
            column_view = column_view.push(
                container(text("…").size(14).style(|theme: &Theme| iced::widget::text::Style {
                    color: Some(theme.extended_palette().secondary.base.text.scale_alpha(0.9)),
                }))
                .padding([2, 6])
                .width(Length::Fill),
            );
        }

        let open_content: Element<'a, Message<Host>> = if render_state.is_search {
            file_name_link(display, abs)
        } else {
            let file_name = file_row_label(app, view_ctx, display, abs);
            let light = matches!(view_ctx.verb, "读取" | "编辑");
            tool_file_left(
                app.i18n.__(view_ctx.verb),
                file_name_link(&file_name, abs),
                light,
                view_ctx.read_range.as_deref().map(str::to_owned),
            )
        };

        let open_row = container(open_content).padding([3, 10]).width(Length::Fill);

        if view_ctx.is_edit_like
            && !render_state.is_search
            && let Some(rel) = relative_to_project_root(app.project_path, abs)
            && let Some(change) = changes_by_path.get(rel.as_str())
        {
            let title = format!("{}  +{}-{}", rel, change.additions, change.deletions);
            column_view = column_view.push(edit_file_change_block(
                app,
                view_ctx.msg_idx,
                view_ctx.tool_idx,
                abs,
                rel,
                edit_result_label(&view_ctx.tool_name, view_ctx.is_running, view_ctx.is_error),
                file_row_label(app, view_ctx, display, abs),
                Some((change.additions, change.deletions)),
                title,
                change.before.clone(),
                change.after.clone(),
                render_diff,
            ));
            continue;
        }

        if let Some((title, file, after)) = fallback_edit_diff_payload(app, view_ctx, display, abs)
        {
            column_view = column_view.push(edit_file_change_block(
                app,
                view_ctx.msg_idx,
                view_ctx.tool_idx,
                abs,
                file,
                edit_result_label(&view_ctx.tool_name, view_ctx.is_running, view_ctx.is_error),
                file_row_label(app, view_ctx, display, abs),
                None,
                title,
                String::new(),
                after,
                render_diff,
            ));
            continue;
        }

        column_view = column_view.push(crate::card_input::file_menu_area(
            open_row,
            abs.to_owned(),
            Message::FileMenu,
        ));
    }

    if render_state.tail_omitted > 0 {
        column_view = column_view.push(
            container(
                text(
                    app.i18n
                        .format("… 省略%u条", &[render_state.tail_omitted.into()])
                        .expect("valid omitted item template"),
                )
                .size(14)
                .style(|theme: &Theme| iced::widget::text::Style {
                    color: Some(theme.extended_palette().secondary.base.text.scale_alpha(0.8)),
                }),
            )
            .padding([2, 6])
            .width(Length::Fill),
        );
    }

    if !render_state.filter_query.is_empty() && render_state.is_empty_filtered {
        column_view = column_view.push(
            container(text(app.i18n.__("没有匹配的文件")).size(14).style(|theme: &Theme| {
                iced::widget::text::Style {
                    color: Some(theme.extended_palette().secondary.base.text.scale_alpha(0.65)),
                }
            }))
            .padding([2, 6])
            .width(Length::Fill),
        );
    } else if render_state.total_items == 0 {
        column_view = column_view.push(
            container(
                text(if render_state.is_search {
                    app.i18n.__("未返回可定位的文件结果")
                } else {
                    app.i18n.__("没有可展示的文件")
                })
                .size(14)
                .style(|theme: &Theme| iced::widget::text::Style {
                    color: Some(theme.extended_palette().secondary.base.text.scale_alpha(0.65)),
                }),
            )
            .padding([2, 6])
            .width(Length::Fill),
        );
    }

    column_view
}

pub(super) fn file_row_label(
    _app: &FilesInput<'_>,
    _view_ctx: &super::FilesViewContext<'_, '_>,
    display: &str,
    _abs: &str,
) -> String {
    file_name_only(display)
}

pub(super) fn fallback_edit_diff_payload(
    app: &FilesInput<'_>,
    view_ctx: &super::FilesViewContext<'_, '_>,
    display: &str,
    abs: &str,
) -> Option<(String, String, String)> {
    if !view_ctx.is_edit_like {
        return None;
    }

    let input_path =
        tool_input_path(&view_ctx.input).and_then(|path| resolve_path(app.project_path, &path))?;
    if input_path != abs {
        return None;
    }

    let after = file_preview(&view_ctx.tool_name, &view_ctx.input, &view_ctx.output)?;
    let after = after.trim().to_string();
    if after.is_empty() {
        return None;
    }

    let file =
        relative_to_project_root(app.project_path, abs).unwrap_or_else(|| display.to_string());
    let title = app
        .i18n
        .format("%s  写入内容", &[file.as_str().into()])
        .expect("valid file preview template");
    Some((title, file, after))
}

pub(super) fn edit_file_expand_key(msg_idx: usize, tool_idx: usize, path: &str) -> String {
    format!("{msg_idx}:{tool_idx}:{path}")
}

pub(super) fn edit_file_change_block<'a, Host: Clone + 'static>(
    app: &FilesInput<'a>,
    msg_idx: usize,
    tool_idx: usize,
    abs: &str,
    file: String,
    verb: &'static str,
    file_name: String,
    counts: Option<(usize, usize)>,
    title: String,
    before: String,
    after: String,
    render_diff: &impl Fn(String, Option<String>, String, String) -> Element<'a, Host>,
) -> Element<'a, Message<Host>> {
    let expand_key = edit_file_expand_key(msg_idx, tool_idx, &file);
    let file_expanded = app.edit_diff_expanded(&expand_key);
    let hover_key = tool_file_hover_key(msg_idx, tool_idx, abs);
    let is_hovered = app.file_hovered == Some(hover_key.as_str());
    let toggle_message = Message::ToggleToolFile(msg_idx, tool_idx, file.clone());
    let diff_payload = Arc::new((title, file, before, after));
    let on_open_diff = {
        let diff_payload = Arc::clone(&diff_payload);
        move || Message::OpenChatTextDiff {
            title: diff_payload.0.clone(),
            file: diff_payload.1.clone(),
            before: diff_payload.2.clone(),
            after: diff_payload.3.clone(),
        }
    };

    let mut header = row![
        edit_verb_text(app.i18n.__(verb)),
        edit_file_name_link(abs, file_name),
        external_diff_button_with(app.i18n, on_open_diff),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if let Some((adds, dels)) = counts {
        header = header.push(edit_change_counts(adds, dels));
    }

    let toggle_slot = if is_hovered {
        view_changes_toggle_button(file_expanded, toggle_message.clone())
    } else {
        Space::new().width(Length::Fixed(EDIT_TOGGLE_SLOT_WIDTH)).into()
    };
    header = header.push(toggle_slot);

    let header = mouse_area(container(header).width(Length::Fill))
        .on_press(toggle_message)
        .interaction(mouse::Interaction::Pointer);
    let header = crate::card_input::file_menu_area(header, abs.to_owned(), Message::FileMenu);

    let block: Element<'a, Message<Host>> = if file_expanded {
        let diff_body = container(
            render_diff(
                diff_payload.0.clone(),
                Some(diff_payload.1.clone()),
                diff_payload.2.clone(),
                diff_payload.3.clone(),
            )
            .map(Message::Diff),
        )
        .width(Length::Fill)
        .clip(true);
        column![header, diff_body].spacing(0).into()
    } else {
        header.into()
    };

    mouse_area(container(block).width(Length::Fill))
        .on_enter(Message::ToolFileHover(hover_key))
        .on_exit(Message::ToolFileHoverLeave)
        .into()
}

pub(super) fn edit_file_name_link<'a, Host: Clone + 'static>(
    abs: &str,
    file_name: String,
) -> Element<'a, Message<Host>> {
    file_name_link(&file_name, abs)
}

pub(super) fn edit_verb_text<'a, Host: Clone + 'static>(
    verb: &'static str,
) -> Element<'a, Message<Host>> {
    text(verb)
        .size(14)
        .style(move |theme: &Theme| {
            let is_dark = theme.palette().background.r
                + theme.palette().background.g
                + theme.palette().background.b
                < 1.5;
            iced::widget::text::Style {
                color: Some(if is_dark {
                    theme.palette().text.scale_alpha(0.76)
                } else {
                    theme.extended_palette().secondary.base.text.scale_alpha(0.65)
                }),
            }
        })
        .into()
}

#[cfg(test)]
pub(super) fn external_diff_button<'a, Host: Clone + 'static>(
    i18n: desktop_i18n::I18n,
    on_press: Message<Host>,
) -> Element<'a, Message<Host>> {
    button(view_changes_pill(i18n))
        .padding([0, 2])
        .style(edit_file_change_button_style)
        .on_press(on_press)
        .into()
}

pub(super) fn external_diff_button_with<'a, Host: Clone + 'static>(
    i18n: desktop_i18n::I18n,
    on_press: impl Fn() -> Message<Host> + 'a,
) -> Element<'a, Message<Host>> {
    button(view_changes_pill(i18n))
        .padding([0, 2])
        .style(edit_file_change_button_style)
        .on_press_with(on_press)
        .into()
}

pub(super) fn view_changes_toggle_button<'a, Host: Clone + 'static>(
    expanded: bool,
    on_press: Message<Host>,
) -> Element<'a, Message<Host>> {
    button(
        icon_svg(if expanded { Icon::ChevronDown } else { Icon::ChevronRight })
            .width(Length::Fixed(10.0))
            .height(Length::Fixed(10.0))
            .style(|theme: &Theme, _status| svg::Style {
                color: Some(view_changes_secondary_text(theme)),
            }),
    )
    .padding([2, 4])
    .style(edit_file_change_button_style)
    .on_press(on_press)
    .into()
}

pub(super) fn view_changes_pill<'a, Host: Clone + 'static>(
    i18n: desktop_i18n::I18n,
) -> Element<'a, Message<Host>> {
    text(i18n.__("查看变更")).size(14).into()
}

pub(super) fn view_changes_secondary_text(theme: &Theme) -> Color {
    let is_dark =
        theme.palette().background.r + theme.palette().background.g + theme.palette().background.b
            < 1.5;
    if is_dark {
        theme.palette().text.scale_alpha(0.72)
    } else {
        theme.extended_palette().secondary.base.text.scale_alpha(0.74)
    }
}

pub(super) fn edit_file_change_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let text_color = match status {
        iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
            theme.extended_palette().primary.base.color
        }
        _ => view_changes_secondary_text(theme),
    };
    iced::widget::button::Style {
        background: None,
        text_color,
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 8.0.into() },
        shadow: Default::default(),
        ..Default::default()
    }
}

pub(super) fn tool_file_hover_key(msg_idx: usize, tool_idx: usize, abs: &str) -> String {
    format!("{msg_idx}:{tool_idx}:{abs}")
}

pub(super) fn tool_file_left<'a, Host: Clone + 'static>(
    verb: &'static str,
    file_name: Element<'a, Message<Host>>,
    light: bool,
    read_range: Option<String>,
) -> Element<'a, Message<Host>> {
    let verb_text = text(verb).size(14).style(move |theme: &Theme| iced::widget::text::Style {
        color: Some(if crate::card_style::is_dark_theme(theme) {
            theme.palette().text.scale_alpha(0.76)
        } else if light {
            theme.extended_palette().secondary.base.text.scale_alpha(0.65)
        } else {
            theme.extended_palette().secondary.base.text
        }),
    });

    let mut row_view = row![verb_text, file_name].spacing(8).align_y(Alignment::Center);

    if let Some(range) = read_range {
        row_view = row_view.push(container(Space::new()).width(Length::Fill)).push(
            text(range).size(14).style(|theme: &Theme| {
                let is_dark = theme.palette().background.r
                    + theme.palette().background.g
                    + theme.palette().background.b
                    < 1.5;
                iced::widget::text::Style {
                    color: Some(if is_dark {
                        theme.palette().text.scale_alpha(0.72)
                    } else {
                        theme.extended_palette().secondary.base.text.scale_alpha(0.65)
                    }),
                }
            }),
        );
    }

    row_view.into()
}

pub(super) fn edit_result_label(tool_name: &str, is_running: bool, is_error: bool) -> &'static str {
    if matches!(tool_name, "write" | "file_write") {
        if is_running {
            "写入中"
        } else if is_error {
            "写入失败"
        } else {
            "已写入"
        }
    } else if is_running {
        "编辑中"
    } else if is_error {
        "编辑失败"
    } else {
        "已编辑"
    }
}

pub(super) fn edit_change_counts<'a, Host: Clone + 'static>(
    adds: usize,
    dels: usize,
) -> Element<'a, Message<Host>> {
    row![
        text(format!("+{}", adds)).size(14).font(bold_font()).style(|theme: &Theme| {
            iced::widget::text::Style { color: Some(theme.extended_palette().success.base.color) }
        }),
        text(format!("-{}", dels)).size(14).font(bold_font()).style(|theme: &Theme| {
            iced::widget::text::Style { color: Some(theme.extended_palette().danger.base.color) }
        })
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .into()
}

fn relative_to_project_root(root: Option<&str>, abs: &str) -> Option<String> {
    let rel = std::path::Path::new(abs).strip_prefix(std::path::Path::new(root?)).ok()?;
    Some(rel.to_string_lossy().trim_start_matches('/').to_string())
}
