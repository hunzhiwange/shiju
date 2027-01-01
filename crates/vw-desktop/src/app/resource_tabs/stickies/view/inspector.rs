use super::*;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use iced::widget::column;

fn status(state: &State, i18n: I18n) -> View<'static> {
    let label = match state.sync {
        Sync::Ready => "已保存",
        Sync::Pending | Sync::Saving(_) => "保存中",
        Sync::SaveFailed | Sync::Conflict => "未保存",
        _ => "加载中…",
    };
    text(i18n.__(label)).size(11).style(settings_muted_text_style).into()
}

fn mode(preview: bool, action: Action, i18n: I18n) -> View<'static> {
    if preview {
        tool(Icon::Pencil, i18n.__("编辑 Markdown"), action, false)
    } else {
        tool(Icon::Eye, i18n.__("预览 Markdown"), action, false)
    }
}

fn pin(note: &Note, event: Action, i18n: I18n) -> View<'static> {
    tool(
        Icon::PinAngleFill,
        i18n.__(if note.pinned { "取消置顶" } else { "置顶" }),
        event,
        note.pinned,
    )
}

pub(in crate::app::resource_tabs::stickies) fn floating<'a>(
    state: &'a State,
    id: window::Id,
    w: &'a windows::Floating,
    i18n: I18n,
    size: iced::Size,
) -> View<'a> {
    let note = &state.board.notes[w.index];
    let fold = if w.expanded_size.is_some() {
        tool(Icon::ChevronDown, i18n.__("展开"), Action::WindowFold(id, None), false)
    } else {
        tool(Icon::ChevronUp, i18n.__("折叠"), Action::WindowFold(id, Some(size)), false)
    };
    let bar = row![fold, pin(note, Action::WindowPin(id), i18n)]
        .padding([0, 6])
        .align_y(Alignment::Center)
        .spacing(4);
    if w.expanded_size.is_some() {
        let title = state
            .document(w.index)
            .first_line()
            .or_else(|| note.attachments.first().map(|file| file.name.clone()))
            .unwrap_or_else(|| i18n.__("空白便签").to_owned());
        let label = SingleLineLabel::new(title, 13.0).color_maybe(Some(INK));
        let expand = button(container(label).center_y(Length::Fill))
            .width(Length::Fill)
            .height(28)
            .padding([0, 9])
            .style(move |theme, status| button::Style {
                shadow: Shadow::default(),
                ..paper_style(theme, note.paper, false, status)
            })
            .on_press(send(Action::WindowFold(id, None)));
        return container(bar.push(expand)).padding(4).into();
    }
    let bar = bar
        .push(mode(w.editor.is_none(), Action::WindowPreview(id), i18n))
        .push(Space::new().width(Length::Fill))
        .push(status(state, i18n));
    let cursor = w.editor.as_ref().map(|e| e.cursor());
    let bar = bar.push(tool(
        Icon::Paperclip,
        i18n.__("添加附件"),
        Action::Files(note_files::Action::Pick(w.index, cursor)),
        false,
    ));
    let sheet = content::sheet(state, &w.toolbar, w.index, w.editor.as_ref(), Some(id), i18n);
    column![
        bar,
        w.editor.as_ref().map(|_| markdown::fixed_bar(
            &w.toolbar,
            markdown::Target::Sticky(Some(id)),
            i18n
        )),
        state.files.wrap(w.index, &note.attachments, true, cursor, sheet, i18n, file_message)
    ]
    .padding(4)
    .into()
}

fn swatch(
    color: Color,
    selected: bool,
    label: &'static str,
    event: Action,
    dark: bool,
) -> View<'static> {
    let face: View<'static> = if selected {
        icon(Icon::Check)
            .style(move |_, _| svg::Style { color: Some(if dark { Color::WHITE } else { INK }) })
            .into()
    } else {
        Space::new().into()
    };
    let control = button(container(face).center(Length::Fill))
        .width(26)
        .height(26)
        .padding(0)
        .on_press(send(event))
        .style(move |theme, status| {
            let mut style = rounded_action_btn_style(theme, status);
            style.background = Some(color.into());
            style.border = Border {
                radius: 13.0.into(),
                width: if selected {
                    3.0
                } else if status == button::Status::Hovered {
                    2.0
                } else {
                    1.0
                },
                color: if selected {
                    theme.palette().primary
                } else {
                    theme.palette().text.scale_alpha(0.24)
                },
            };
            style
        });
    resource_tooltip(control, label, None)
}

fn styles(note: &Note, i18n: I18n) -> View<'static> {
    let names = [
        "柠檬黄",
        "玫瑰粉",
        "天蓝",
        "杏橙",
        "薄荷绿",
        "象牙白",
        "奶油黄",
        "珊瑚红",
        "湖蓝",
        "青柠绿",
        "丁香紫",
        "浅灰",
    ];
    let colors = grid(PAPERS.into_iter().zip(names).map(|(p, name)| {
        container(swatch(paper_color(p), p == note.paper, i18n.__(name), Action::Color(p), false))
            .center_x(Length::Fill)
            .into()
    }))
    .columns(6)
    .height(Length::Shrink)
    .spacing(5);
    let inks = [
        (Ink::Graphite, "石墨"),
        (Ink::Black, "黑色"),
        (Ink::Blue, "蓝色"),
        (Ink::Red, "红色"),
        (Ink::Green, "绿色"),
        (Ink::Sepia, "棕色"),
    ];
    let inks = grid(inks.into_iter().map(|(ink, name)| {
        container(swatch(paper::ink(ink), ink == note.ink, i18n.__(name), Action::Ink(ink), true))
            .center_x(Length::Fill)
            .into()
    }))
    .columns(6)
    .height(Length::Shrink)
    .spacing(5);
    let designs = grid(paper::STYLES.into_iter().map(|(shape, label)| {
        let sample = canvas(paper::Sheet(shape, note.paper, shape == note.shape))
            .width(if shape == Shape::Round { Length::Fixed(49.0) } else { Length::Fill })
            .height(if shape == Shape::Bookmark { 37 } else { 53 });
        let content = column![sample, text(i18n.__(label)).size(11)].align_x(Alignment::Center);
        button(content)
            .padding(2)
            .width(Length::Fill)
            .on_press(send(Action::Shape(shape)))
            .style(quiet_button_style)
            .into()
    }))
    .columns(3)
    .height(Length::Shrink)
    .spacing(4);
    scroll(
        column![
            text(i18n.__("纸张颜色")).font(bold()).size(13),
            colors,
            text(i18n.__("墨水颜色")).font(bold()).size(13),
            inks,
            text(i18n.__("纸张样式")).font(bold()).size(13),
            designs,
        ]
        .spacing(10)
        .into(),
    )
}

fn reminders(note: &Note, i18n: I18n) -> View<'static> {
    let times = [
        (5, "5 分钟后"),
        (10, "10 分钟后"),
        (15, "15 分钟后"),
        (30, "30 分钟后"),
        (60, "1 小时后"),
        (120, "2 小时后"),
        (1440, "24 小时后"),
    ];
    let mut body = column![text(i18n.__("提醒我")).size(16).font(bold())].spacing(8);
    if let Some(date) = note.reminder.and_then(DateTime::from_timestamp_millis) {
        body = body
            .push(text(date.with_timezone(&Local).format("%Y-%m-%d  %H:%M").to_string()).size(14))
            .push(action(i18n.__("取消提醒"), Action::Remind(None)));
    }
    body = body
        .push(
            grid(
                times
                    .into_iter()
                    .map(|(mins, label)| action(i18n.__(label), Action::Remind(Some(mins)))),
            )
            .columns(2)
            .spacing(6)
            .height(Length::Shrink),
        )
        .push(
            text(i18n.__("提醒仅在应用运行且已加载便签板时生效"))
                .size(12)
                .style(settings_muted_text_style),
        );
    scroll(body.into())
}

pub(super) fn inspector<'a>(
    state: &'a State,
    pane: &'a Pane,
    index: usize,
    i18n: I18n,
    compact: bool,
) -> View<'a> {
    let note = &state.board.notes[index];
    let trash = note.folder == Folder::Trash;
    let mut top = row![].align_y(Alignment::Center).spacing(3);
    if compact || pane.panel != Panel::Note {
        let back =
            if pane.panel == Panel::Note { Action::Back } else { Action::Panel(Panel::Note) };
        top = top.push(tool(Icon::ArrowLeft, i18n.__("返回"), back, false));
    }
    if pane.panel != Panel::Note {
        let (title, controls) = if pane.panel == Panel::Paper {
            ("便签外观", styles(note, i18n))
        } else {
            ("提醒", reminders(note, i18n))
        };
        top = top
            .push(text(i18n.__(title)).font(bold()).size(15))
            .push(Space::new().width(Length::Fill))
            .push(container(action(i18n.__("完成"), Action::Panel(Panel::Note))).width(65));
        return column![top, controls]
            .spacing(12)
            .padding(12)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    }
    if !trash {
        top = top
            .push(mode(pane.preview, Action::Preview, i18n))
            .push(tool(Icon::Palette, i18n.__("便签外观"), Action::Panel(Panel::Paper), false))
            .push(pin(note, Action::Pin, i18n));
        #[cfg(not(target_arch = "wasm32"))]
        if note.folder == Folder::Board {
            top = top.push(tool(
                Icon::Bell,
                i18n.__("提醒"),
                Action::Panel(Panel::Reminder),
                note.reminder.is_some(),
            ));
        }
    }
    let cursor = Some(pane.editor.cursor());
    #[cfg(not(target_arch = "wasm32"))]
    let desktop = (note.folder == Folder::Board).then(|| {
        let open = state.window_id(index).is_some();
        let (label, event) = if open {
            ("从桌面隐藏", Action::Hide(index))
        } else {
            ("显示在桌面", Action::Float(index))
        };
        (i18n.__(label), event, open)
    });
    #[cfg(not(target_arch = "wasm32"))]
    if !trash {
        top = top.push(tool(
            Icon::Paperclip,
            i18n.__("添加附件"),
            Action::Files(note_files::Action::Pick(index, cursor)),
            false,
        ));
        if let Some((label, event, open)) = &desktop {
            top = top.push(tool(Icon::Monitor, label, event.clone(), *open));
        }
    }
    top = top.push(Space::new().width(Length::Fill)).push(status(state, i18n));
    let editor = (!pane.preview && !trash).then_some(&pane.editor);
    let sheet = content::sheet(state, &pane.toolbar, index, editor, None, i18n);
    let sheet =
        state.files.wrap(index, &note.attachments, !trash, cursor, sheet, i18n, file_message);
    let mut panel = column![
        top,
        editor.map(|_| markdown::fixed_bar(&pane.toolbar, markdown::Target::Sticky(None), i18n)),
        sheet
    ]
    .spacing(7)
    .padding([10, 12])
    .width(Length::Fill)
    .height(Length::Fill);
    let date = row![
        icon(Icon::Clock),
        text(timestamp(note, false)).size(12).style(settings_muted_text_style)
    ]
    .align_y(Alignment::Center)
    .spacing(6);
    let created = DateTime::from_timestamp_millis(note.created)
        .map(|d| d.with_timezone(&Local).format("%Y-%m-%d  %H:%M").to_string())
        .unwrap_or_default();
    let dates = format!(
        "{}  {}  ·  {}  {}",
        i18n.__("创建时间"),
        created,
        i18n.__("修改时间"),
        timestamp(note, false)
    );
    let footer = row![resource_tooltip(date, dates, None), Space::new().width(Length::Fill)]
        .align_y(Alignment::Center)
        .spacing(6);
    #[cfg(not(target_arch = "wasm32"))]
    let footer = footer.push(tool(Icon::Download, i18n.__("导出 Markdown"), Action::Export, false));
    panel = panel.push(footer);
    if trash {
        let (label, event) = if pane.confirm_delete {
            panel = panel.push(text(i18n.__("永久删除这张便签？")).size(13));
            ("取消", Action::Delete(false))
        } else {
            ("恢复", Action::Move(Folder::Board))
        };
        return panel
            .push(
                row![
                    action(i18n.__(label), event),
                    action(i18n.__("永久删除"), Action::Delete(true))
                ]
                .spacing(6),
            )
            .into();
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some((label, event, _)) = desktop {
        panel = panel.push(action(label, event));
    }
    let (label, destination) = if note.folder == Folder::Archive {
        ("取消归档", Folder::Board)
    } else {
        ("归档", Folder::Archive)
    };
    panel
        .push(
            row![
                action(i18n.__("创建副本"), Action::Duplicate),
                action(i18n.__(label), Action::Move(destination))
            ]
            .spacing(6),
        )
        .push(action(i18n.__("移到回收站"), Action::Move(Folder::Trash)))
        .into()
}
