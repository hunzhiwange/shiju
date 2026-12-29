use super::*;
use crate::app::components::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, danger_action_btn_style,
    rounded_action_btn_style, settings_muted_text_style, settings_text_editor_style,
    settings_text_input, settings_text_input_style,
};
use chrono::{DateTime, Local};
use desktop_assets::assets::{self, Icon};
use desktop_i18n::I18n;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_workspace::views::project::layout::work_resources::resource_tooltip;
use iced::widget::{Space, button, column, container, responsive, row, rule, stack, svg, text};
use iced::{Alignment, Border, Color, Element, Font, Length, Padding, Theme, font};

mod panels;
mod sheet;
mod shortcuts;

type View<'a> = Element<'a, Message>;

fn accent(theme: &Theme) -> Color {
    if theme.extended_palette().is_dark {
        Color::from_rgb8(113, 211, 150)
    } else {
        Color::from_rgb8(44, 135, 79)
    }
}

fn weight() -> Font {
    Font { weight: font::Weight::Semibold, ..Font::DEFAULT }
}

fn scrollbar() -> scrollable::Scrollbar {
    scrollable::Scrollbar::new().width(4).scroller_width(4)
}

fn icon(kind: Icon, marked: bool) -> svg::Svg<'static> {
    svg::Svg::new(assets::get_icon(kind)).width(16).height(16).style(move |theme: &Theme, _| {
        svg::Style {
            color: Some(if marked {
                accent(theme)
            } else {
                theme.palette().text.scale_alpha(0.78)
            }),
        }
    })
}

fn quiet(theme: &Theme, status: button::Status, marked: bool) -> button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    style.border = Border { radius: 7.0.into(), ..Default::default() };
    if marked {
        let opacity = match status {
            button::Status::Hovered => 0.24,
            button::Status::Pressed => 0.32,
            _ => 0.15,
        };
        style.background = Some(accent(theme).scale_alpha(opacity).into());
    } else if status == button::Status::Active {
        style.background = None;
    }
    style
}

fn tool(kind: Icon, label: &'static str, action: Action, marked: bool) -> View<'static> {
    tool_with_width(kind, label, action, marked, 30.0)
}

fn tool_with_width(
    kind: Icon,
    label: &'static str,
    action: Action,
    marked: bool,
    width: f32,
) -> View<'static> {
    let control = button(container(icon(kind, marked)).center(Length::Fill))
        .padding(0)
        .width(width)
        .height(30)
        .on_press(send(action))
        .style(move |theme, status| quiet(theme, status, marked));
    resource_tooltip(control, label, None)
}

fn selection_actions(pane: &Editor, i18n: I18n) -> View<'static> {
    use desktop_ui_controls::text_editor_context_menu::{redo_shortcut, undo_shortcut};
    use markdown::Command;
    let paste = note_files::Action::Paste(pane.selected, Some(pane.editor.cursor()));
    let history = |label: &'static str, shortcut: &'static str, command| {
        button(
            row![text(label).size(12), text(shortcut).size(11)]
                .spacing(6)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([4, 6])
        .style(|theme, status| quiet(theme, status, false))
        .on_press(send(Action::Format(command)))
    };
    let actions = row![
        tool(Icon::Copy, i18n.__("复制"), Action::Format(Command::Copy), false),
        tool(Icon::Scissors, i18n.__("剪切"), Action::Format(Command::Cut), false),
        tool(Icon::Clipboard, i18n.__("粘贴"), Action::Files(paste), false),
        Space::new().width(Length::Fill),
        tool(Icon::Trash, i18n.__("删除"), Action::Format(Command::Delete), false),
    ]
    .spacing(4);
    column![
        actions,
        row![
            history(i18n.__("撤销"), undo_shortcut(), Command::Undo),
            history(i18n.__("重做"), redo_shortcut(), Command::Redo),
        ],
    ]
    .spacing(4)
    .into()
}

fn sheet_cell_preview<'a>(
    sheet: &'a Sheet,
    key: u16,
    value: &'a str,
    i18n: I18n,
) -> Option<&'a str> {
    let s = value.trim();
    if s.is_empty() {
        return None;
    }
    if let ColumnType::Checkbox(labels) = sheet.cell_type(key)
        && !s.starts_with('=')
        && let Some(state) = table::checked(labels, s.strip_prefix('\'').unwrap_or(s), i18n)
    {
        let (yes, no) = table::checkbox_labels(labels, i18n);
        return Some(if state { yes } else { no });
    }
    Some(s)
}

fn summary(note: &Note, doc: Option<&markdown::Document>, i18n: I18n) -> (String, String) {
    let mut lines: Box<dyn Iterator<Item = String> + '_> = match &note.body {
        Body::Text(_) => Box::new(doc.into_iter().flat_map(markdown::Document::plain_lines)),
        Body::Sheet(sheet) => Box::new(
            sheet
                .cells
                .iter()
                .filter_map(move |(&key, cell)| sheet_cell_preview(sheet, key, &cell.value, i18n))
                .map(str::to_owned),
        ),
    };
    let title = if note.title.trim().is_empty() {
        lines.next().unwrap_or_else(|| match note.body {
            Body::Text(_) => i18n.__("新建文字备忘录").to_owned(),
            Body::Sheet(_) => i18n.__("新建表格备忘录").to_owned(),
        })
    } else {
        note.title.trim().to_owned()
    };
    let preview = lines
        .take(3)
        .map(|s| s.chars().take(64).collect::<String>())
        .collect::<Vec<_>>()
        .join(" · ");
    (title.chars().take(80).collect(), preview)
}

fn progress(doc: &markdown::Document) -> Option<View<'static>> {
    let (done, total) = doc.progress();
    (total > 0).then(|| {
        row![icon(Icon::ListTask, done == total), text(format!("{done}/{total}")).size(12)]
            .spacing(3)
            .align_y(Alignment::Center)
            .into()
    })
}

pub(super) fn matches(note: &Note, query: &str, i18n: I18n) -> bool {
    query.is_empty()
        || note.title.to_lowercase().contains(query)
        || match &note.body {
            Body::Text(body) => body.to_lowercase().contains(query),
            Body::Sheet(sheet) => sheet.cells.iter().any(|(&key, cell)| {
                cell.value.to_lowercase().contains(query)
                    || sheet_cell_preview(sheet, key, &cell.value, i18n)
                        .is_some_and(|preview| preview.to_lowercase().contains(query))
            }),
        }
}

fn modified(timestamp: i64) -> String {
    if timestamp == 0 {
        return String::new();
    }
    let Some(date) = DateTime::from_timestamp_millis(timestamp) else { return String::new() };
    let date = date.with_timezone(&Local);
    let format = if date.date_naive() == Local::now().date_naive() { "%H:%M" } else { "%Y-%m-%d" };
    date.format(format).to_string()
}

fn batch(command: BatchCommand) -> Message {
    send(Action::Batch(command))
}

fn actions(state: &State, single: Option<usize>) -> Vec<note_batch::Item> {
    let pinned = single.map_or_else(
        || state.batch.selected.iter().all(|&i| state.book.notes[i].placement.pinned),
        |i| state.book.notes[i].placement.pinned,
    );
    let mut items = if state.trash {
        vec![(
            Icon::ArrowCounterClockwise,
            "恢复",
            send(single.map_or(Action::BatchRestore, Action::Restore)),
        )]
    } else {
        vec![
            (
                Icon::PinAngleFill,
                if pinned { "取消置顶" } else { "置顶" },
                send(single.map_or(Action::BatchPin(!pinned), Action::ListPin)),
            ),
            (
                if state.archive { Icon::ArrowCounterClockwise } else { Icon::Archive },
                if state.archive { "取消归档" } else { "归档" },
                send(single.map_or(Action::BatchArchive, Action::Archive)),
            ),
        ]
    };
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(index) = single.filter(|_| !state.trash) {
        let label =
            if state.window_id(index).is_some() { "从桌面隐藏" } else { "显示在桌面" };
        items.push((Icon::Monitor, label, send(Action::DesktopRow(index))));
    }
    items.push((
        Icon::Trash,
        if state.trash { "永久删除" } else { "移到回收站" },
        send(single.map_or(Action::Batch(BatchCommand::Delete), Action::DeleteRow)),
    ));
    if let Some(index) = single {
        items.push((Icon::ListTask, "多选", batch(BatchCommand::Toggle(index))));
    }
    items
}

fn sidebar(state: &State, i18n: I18n, compact: bool) -> View<'static> {
    let mut header = row![
        text(i18n.__(if state.trash {
            "回收站"
        } else if state.archive {
            "已归档"
        } else {
            "备忘录"
        }))
        .font(weight())
        .size(16)
        .width(Length::Fill),
        tool(Icon::PencilSquare, i18n.__("新建文字备忘录"), Action::Create(false), false),
        tool(Icon::Table, i18n.__("新建表格备忘录"), Action::Create(true), false),
    ]
    .spacing(3)
    .align_y(Alignment::Center)
    .height(50)
    .padding([0, 7]);
    #[cfg(not(target_arch = "wasm32"))]
    {
        header =
            header.push(tool(Icon::CloudUpload, i18n.__("导入 Markdown"), Action::Import, false));
    }
    if compact {
        header = header.push(tool(Icon::X, i18n.__("关闭"), Action::ToggleList(true), false));
    }
    let mut search = stack![
        settings_text_input(i18n.__("搜索备忘录"), &state.query)
            .padding(Padding::from(SETTINGS_CONTROL_PADDING).left(34).right(32))
            .on_input(|value| send(Action::Search(value)))
            .style(|theme, status| {
                let mut style = settings_text_input_style(theme, status);
                style.border.radius = 9.0.into();
                style
            }),
        container(icon(Icon::Search, false)).padding([0, 10]).center_y(Length::Fill)
    ];
    if !state.query.is_empty() {
        search = search.push(
            container(tool(Icon::X, i18n.__("清空搜索"), Action::Search(String::new()), false))
                .align_right(Length::Fill)
                .center_y(Length::Fill),
        );
    }
    let query = state.query.trim().to_lowercase();
    let mut list = column![].spacing(3).padding([0, 7]);
    let visible = state.visible();
    for &index in &visible {
        let note = &state.book.notes[index];
        let selected = if state.batch.active {
            state.batch.selected.contains(&index)
        } else {
            state.main.selected == index
        };
        let doc = state.document(index);
        let (title, preview) = summary(note, doc, i18n);
        let preview_icon = match &note.body {
            Body::Sheet(_) => icon(Icon::Table, selected).width(12).height(12),
            Body::Text(_) => icon(Icon::FileText, selected),
        };
        let item = column![
            row![
                state.batch.active.then(|| icon(
                    if selected { Icon::CheckSquare } else { Icon::Square },
                    selected
                )),
                note.placement.pinned.then(|| icon(Icon::PinAngleFill, true)),
                SingleLineLabel::new(title, 14.0).font(weight()),
                doc.and_then(progress)
            ]
            .spacing(5)
            .align_y(Alignment::Center),
            row![
                preview_icon,
                text(modified(note.modified)).size(12).style(settings_muted_text_style),
                SingleLineLabel::new(preview, 12.0),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        ]
        .spacing(5);
        let item = container(item).padding([10, 11]).width(Length::Fill);
        let item = if state.batch.active {
            button(item).on_press(batch(BatchCommand::Toggle(index)))
        } else {
            button(
                iced::widget::mouse_area(item)
                    .on_press(send(Action::PressRow(index)))
                    .on_release(send(Action::ReleaseRow(index)))
                    .interaction(if state.pressed.is_some() {
                        iced::mouse::Interaction::Grabbing
                    } else {
                        iced::mouse::Interaction::Pointer
                    }),
            )
            .on_press(send(Action::Select(index)))
        }
        .padding(0)
        .width(Length::Fill)
        .style(move |theme, status| quiet(theme, status, selected));
        list = list.push(note_batch::menu(
            item.into(),
            state.menu.filter(|(row, _)| *row == index).map(|(_, point)| point),
            move |point| send(Action::ListMenu(Some((index, point)))),
            send(Action::ListMenu(None)),
            i18n,
            batch,
            || actions(state, (!state.batch.active).then_some(index)),
        ));
    }
    if visible.is_empty() {
        list = list.push(
            container(
                text(i18n.__(if !query.is_empty() {
                    "没有匹配项"
                } else if state.trash {
                    "回收站是空的"
                } else {
                    "没有备忘录"
                }))
                .size(13)
                .style(settings_muted_text_style),
            )
            .padding(15)
            .center_x(Length::Fill),
        );
    }
    let list = scrollable(list)
        .height(Length::Fill)
        .direction(scrollable::Direction::Vertical(scrollbar()));
    let list = iced::widget::mouse_area(list)
        .on_exit(send(Action::CancelRowDrag))
        .on_release(send(Action::CancelRowDrag));
    let folder = |kind, label: &'static str, action, selected| {
        button(
            row![icon(kind, selected), text(i18n.__(label)).size(12)]
                .spacing(4)
                .align_y(Alignment::Center),
        )
        .padding([5, 6])
        .style(move |theme, status| quiet(theme, status, selected))
        .on_press(send(action))
    };
    container(column![
        container(header).padding([0, 7]),
        row![
            folder(Icon::FileText, "备忘录", Action::BrowseMain, !state.archive && !state.trash),
            folder(Icon::Archive, "已归档", Action::BrowseArchive, state.archive),
            folder(Icon::Trash, "回收站", Action::BrowseTrash, state.trash),
        ]
        .spacing(4)
        .padding([4, 12])
        .wrap()
        .vertical_spacing(4),
        container(search).padding([0, 12]),
        (!state.batch.confirming).then(|| {
            container(state.batch.toolbar(
                i18n,
                batch,
                actions(state, None),
                state.trash,
                visible.len(),
            ))
            .padding([4, 10])
        }),
        list,
    ])
    .height(Length::Fill)
    .width(Length::Fill)
    .style(|theme: &Theme| container::Style {
        background: Some(theme.extended_palette().background.weak.color.scale_alpha(0.6).into()),
        ..Default::default()
    })
    .into()
}

fn save_indicator(state: &State, pane: &Editor, i18n: I18n) -> View<'static> {
    match state.status {
        Status::Conflict => tool(
            Icon::ArrowRepeat,
            i18n.__("重新加载备忘录"),
            Action::Ask(Some(Confirm::Reload)),
            false,
        ),
        Status::SaveFailed => tool(Icon::ArrowRepeat, i18n.__("重试保存"), Action::Retry, false),
        Status::Pending => tool(Icon::Save, i18n.__("立即保存"), Action::Retry, false),
        Status::Saving(_) => resource_tooltip(
            container(icon(Icon::Save, false)).center(30),
            i18n.__("正在保存"),
            None,
        ),
        _ if state.book.notes[pane.selected].modified == 0 => Space::new().into(),
        _ => {
            resource_tooltip(container(icon(Icon::Check, true)).center(30), i18n.__("已保存"), None)
        }
    }
}

fn warning(state: &State, pane: &Editor, i18n: I18n) -> Option<View<'static>> {
    let (prompt, label, action) = match pane.confirmation {
        Some(Confirm::Delete) => return None,
        Some(Confirm::Reload) => ("放弃未保存的修改并重新加载？", "重新加载", Action::Confirm),
        None if state.status == Status::Conflict => (
            "备忘录已在其他设备修改，当前编辑尚未保存",
            "重新加载",
            Action::Ask(Some(Confirm::Reload)),
        ),
        None if state.status == Status::SaveFailed => ("备忘录保存失败", "重试保存", Action::Retry),
        _ => return None,
    };
    let mut bar = row![text(i18n.__(prompt)).size(13).width(Length::Fill)]
        .padding([6, 12])
        .spacing(6)
        .align_y(Alignment::Center);
    if pane.confirmation.is_some() {
        bar = bar.push(
            button(text(i18n.__("取消")).size(13))
                .padding([6, 10])
                .style(rounded_action_btn_style)
                .on_press(send(Action::Ask(None))),
        );
    }
    Some(
        bar.push(
            button(text(i18n.__(label)).size(13))
                .padding([6, 10])
                .style(danger_action_btn_style)
                .on_press(send(action)),
        )
        .into(),
    )
}

fn pin(pane: &Editor, i18n: I18n) -> View<'static> {
    tool(
        Icon::PinAngleFill,
        i18n.__(if pane.pinned { "取消置顶" } else { "置顶" }),
        Action::Pin,
        pane.pinned,
    )
}

pub(super) fn floating<'a>(
    state: &'a State,
    pane: &'a Editor,
    i18n: I18n,
    size: Size,
    theme: &Theme,
) -> View<'a> {
    let note = &state.book.notes[pane.selected];
    if pane.expanded_size.is_some() {
        let (title, _) = summary(note, state.document(pane.selected), i18n);
        let expand = button(
            container(SingleLineLabel::new(title, 13.0).font(weight())).center_y(Length::Fill),
        )
        .padding([0, 8])
        .width(Length::Fill)
        .height(28)
        .on_press(send(Action::Fold(None)))
        .style(|theme, status| quiet(theme, status, true));
        return row![
            tool(Icon::ChevronDown, i18n.__("展开"), Action::Fold(None), false),
            pin(pane, i18n),
            expand,
        ]
        .spacing(2)
        .padding([3, 10])
        .align_y(Alignment::Center)
        .into();
    }
    let base = editor(state, pane, i18n, false, size, theme);
    panels::overlay(base, pane, note, i18n)
}

fn editor<'a>(
    state: &'a State,
    pane: &'a Editor,
    i18n: I18n,
    compact: bool,
    size: Size,
    theme: &Theme,
) -> View<'a> {
    let width = size.width;
    let floating = pane.window.is_some();
    let note = &state.book.notes[pane.selected];
    let trash = note.placement.trashed;
    let title = settings_text_input(i18n.__("无标题"), &note.title)
        .id(pane.id("memo-title"))
        .font(weight())
        .size(SETTINGS_CONTROL_TEXT_SIZE + 2.0)
        .on_input_maybe((!trash).then_some(|value| send(Action::Title(value))))
        .style(|theme, status| {
            let mut style = settings_text_input_style(theme, status);
            if !matches!(status, iced::widget::text_input::Status::Focused { .. }) {
                style.background = Color::TRANSPARENT.into();
                style.border = Border::default();
            }
            style
        });
    let mut header = if floating {
        row![
            tool(Icon::ChevronUp, i18n.__("折叠"), Action::Fold(Some(size)), false),
            pin(pane, i18n),
            title,
        ]
    } else {
        row![
            tool(
                Icon::LayoutSidebar,
                i18n.__("切换备忘录列表"),
                Action::ToggleList(compact),
                false
            ),
            title,
        ]
    }
    .spacing(2)
    .align_y(Alignment::Center)
    .padding([0, 10])
    .height(50);
    if !floating && (compact || state.collapsed) && width >= 375.0 {
        header = header
            .push(tool(Icon::PencilSquare, i18n.__("新建文字备忘录"), Action::Create(false), false))
            .push(tool(Icon::Table, i18n.__("新建表格备忘录"), Action::Create(true), false));
    }
    let mut second = None;
    let cursor = matches!(&note.body, Body::Text(_)).then(|| pane.editor.cursor());
    let body: View<'a> = match &note.body {
        Body::Text(_) => {
            let doc = state.document(pane.selected).expect("text memo has a document");
            if trash || pane.preview {
                if width >= 400.0
                    && let Some(count) = progress(doc)
                {
                    header = header.push(container(count).padding([0, 6]));
                }
                let index = pane.selected;
                let content = markdown::rendered(
                    doc,
                    theme.palette().text,
                    theme.extended_palette().is_dark,
                    usize::MAX,
                    i18n.__("写下备忘…"),
                    |task| (!trash).then(|| send(Action::ToggleTask(pane.selected, task))),
                    |id| {
                        let file = note.attachments.iter().find(|file| file.id == id)?;
                        Some((state.files.picture(index, file, file_message), file.name.clone()))
                    },
                    i18n,
                    move |selected| file_message(note_files::Action::Copy(index, selected)),
                );
                let preview = scrollable(container(content).width(Length::Fill).padding([18, 24]))
                    .height(Length::Fill)
                    .direction(scrollable::Direction::Vertical(scrollbar()));
                let preview =
                    iced::widget::mouse_area(preview).on_double_click(send(Action::Preview));
                #[cfg(not(target_arch = "wasm32"))]
                let preview = if !trash && pane.confirmation.is_none() {
                    stack![preview, Element::new(shortcuts::Shortcuts::Preview { index })]
                } else {
                    stack![preview]
                };
                preview.into()
            } else {
                let anchor = pane.selection_anchor.filter(|_| pane.confirmation.is_none());
                let toolbar = markdown::memo_bar(&pane.toolbar, i18n, anchor.is_none());
                let count = if width >= 335.0 { progress(doc) } else { None };
                let tools = row![toolbar, count].align_y(Alignment::Center).spacing(8);
                second = Some(container(tools).padding([4, 18]).width(Length::Fill));
                let field = markdown::Target::Memo
                    .editor(&pane.editor, pane.selected, theme, pane.id("memo-body"))
                    .height(Length::Fill)
                    .padding([18, 24])
                    .size(16)
                    .line_height(iced::widget::text::LineHeight::Relative(1.6))
                    .placeholder(i18n.__("写下备忘…"))
                    .style(|theme, status| {
                        let mut style = settings_text_editor_style(theme, status);
                        style.border = Border::default();
                        style.background = theme.palette().background.into();
                        style
                    });
                let field = markdown::Target::Memo.with_context_menu(
                    field,
                    &pane.toolbar,
                    i18n,
                    &pane.editor,
                    pane.selected,
                );
                let observer = shortcuts::Shortcuts::TextSelection { visible: anchor.is_some() };
                let field = stack![field, Element::new(observer)];
                let context = pane.toolbar.menu == markdown::Menu::SelectionContext;
                let panel: View<'_> = if anchor.is_some() {
                    let formats = markdown::format_bar(&pane.toolbar, markdown::Target::Memo, i18n);
                    let mut items = column![formats].spacing(4);
                    if context {
                        items = items.push(rule::horizontal(1)).push(selection_actions(pane, i18n));
                    }
                    container(items)
                        .width(236)
                        .padding(6)
                        .style(crate::app::components::system_settings_common::settings_modal_card_style)
                        .into()
                } else {
                    Space::new().into()
                };
                let mut point = anchor.unwrap_or(iced::Point::ORIGIN);
                // Eight 28px controls with 6px padding. Leave room for the selected line.
                point.x -= 118.0;
                let above = if context { 135.0 } else { 66.0 };
                point.y += if point.y >= above { -above } else { 26.0 };
                desktop_ui_controls::overlays::PointBelowOverlay::new(field, panel)
                    .show(anchor.is_some())
                    .anchor(point)
                    .snap_within_target_bounds(true)
                    .close_on_target_click(true)
                    .capture_outside_click(false)
                    .on_close(send(Action::SelectionBar(None)))
                    .on_key_press(|key, _| {
                        matches!(
                            key,
                            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)
                        )
                        .then(|| send(Action::SelectionBar(None)))
                    })
                    .into()
            }
        }
        Body::Sheet(sheet) => {
            if !trash {
                let tools = sheet::tools(sheet, pane, i18n);
                if width > 680.0 {
                    header = header.push(tools);
                } else {
                    second = Some(container(tools).padding([4, 8]).center_x(Length::Fill));
                }
            }
            sheet::grid(sheet, pane, state.insert_count(), i18n, width, trash)
        }
    };
    if !trash && matches!(note.body, Body::Text(_)) {
        let (icon, label) = if pane.preview {
            (Icon::Pencil, i18n.__("编辑 Markdown"))
        } else {
            (Icon::Eye, i18n.__("预览 Markdown"))
        };
        header = header.push(tool(icon, label, Action::Preview, pane.preview));
    }
    #[cfg(not(target_arch = "wasm32"))]
    if !trash {
        header = header.push(tool(
            Icon::Paperclip,
            i18n.__("添加附件"),
            Action::Files(note_files::Action::Pick(pane.selected, cursor)),
            false,
        ));
        if !floating {
            let open = state.window_id(pane.selected).is_some();
            let label = i18n.__(if open { "从桌面隐藏" } else { "显示在桌面" });
            header = header.push(tool(Icon::Monitor, label, Action::Desktop, open));
        }
    }
    let body = state.files.wrap(
        pane.selected,
        &note.attachments,
        !trash,
        cursor,
        body,
        i18n,
        file_message,
    );
    let mut header = header.push(save_indicator(state, pane, i18n));
    if trash {
        header = header.push(tool(
            Icon::ArrowCounterClockwise,
            i18n.__("恢复"),
            Action::Restore(pane.selected),
            false,
        ));
    }
    if !floating {
        header = header.push(tool(
            Icon::Trash,
            i18n.__(if trash { "永久删除" } else { "移到回收站" }),
            Action::Ask(Some(Confirm::Delete)),
            false,
        ));
    }
    column![header, second, rule::horizontal(1), warning(state, pane, i18n), body]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub(in crate::app::resource_tabs) fn view(app: &App) -> View<'_> {
    let state = &app.resource_tabs.memos;
    let i18n = I18n::new(app.general_settings.desktop_locale);
    match state.status {
        Status::LoadFailed => {
            return container(
                column![
                    text(i18n.__("备忘录加载失败")).size(14),
                    button(text(i18n.__("重试")))
                        .padding([7, 16])
                        .style(rounded_action_btn_style)
                        .on_press(send(Action::Retry)),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
            )
            .center(Length::Fill)
            .into();
        }
        Status::Idle | Status::Loading => {
            return container(
                text(i18n.__("正在加载备忘录…")).size(14).style(settings_muted_text_style),
            )
            .center(Length::Fill)
            .into();
        }
        _ => {}
    }
    let base = responsive(move |size| {
        let compact = size.width < 650.0;
        let empty = !state.in_folder(state.main.selected);
        if compact && (state.show_list || empty) {
            return sidebar(state, i18n, true);
        }
        if !empty && (compact || state.collapsed) {
            return editor(state, &state.main, i18n, compact, size, &app.appearance.app_theme);
        }
        let side = (size.width * 0.215).clamp(215.0, 290.0);
        row![
            container(sidebar(state, i18n, false)).width(side),
            rule::vertical(1),
            if empty {
                container(
                    text(i18n.__(if state.trash {
                        "回收站是空的"
                    } else {
                        "没有备忘录"
                    }))
                    .style(settings_muted_text_style),
                )
                .center(Length::Fill)
                .into()
            } else {
                editor(
                    state,
                    &state.main,
                    i18n,
                    false,
                    Size::new(size.width - side - 1.0, size.height),
                    &app.appearance.app_theme,
                )
            }
        ]
        .height(Length::Fill)
        .into()
    })
    .into();
    if state.batch.confirming {
        let (prompt, label) = if state.trash {
            ("永久删除所选备忘录？", "永久删除")
        } else {
            ("将所选备忘录移到回收站？", "移到回收站")
        };
        return panels::delete_dialog(
            base,
            i18n,
            prompt,
            label,
            batch(BatchCommand::Cancel),
            batch(BatchCommand::Confirm),
        );
    }
    if !state.in_folder(state.main.selected) {
        return base;
    }
    panels::overlay(base, &state.main, &state.book.notes[state.main.selected], i18n)
}
