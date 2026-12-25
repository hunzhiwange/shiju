use super::*;
use ColumnType::{Auto, Checkbox, Choice, Date, DateTime, MultiChoice, Number, Text, Time};
use chrono::{Datelike, Months, NaiveDate, NaiveDateTime, Timelike};
use desktop_settings_cron::system_settings_cron::{CalendarSelection, calendar_month};
use std::collections::BTreeSet;

const COLORS: [[u8; 3]; 6] = [
    [75, 159, 111],
    [75, 145, 225],
    [227, 167, 49],
    [207, 100, 107],
    [155, 116, 215],
    [98, 170, 175],
];

pub(in super::super) fn symbol(kind: &ColumnType) -> Icon {
    match kind {
        Auto => Icon::Sliders,
        Text => Icon::Type,
        Number => Icon::ListOl,
        Date | DateTime => Icon::Calendar,
        Time => Icon::Clock,
        Checkbox(_) => Icon::CheckSquare,
        Choice(_) => Icon::ListUl,
        MultiChoice(_) => Icon::ListTask,
    }
}

fn dialog<'a>(
    base: View<'a>,
    title: String,
    body: View<'a>,
    footer: Option<View<'a>>,
    height: u16,
) -> View<'a> {
    let close = send(Action::ClosePanel);
    let header = row![
        text(title).font(weight()).size(16).width(Length::Fill),
        settings_close_button(close.clone())
    ]
    .align_y(Alignment::Center);
    let card =
        settings_modal_layout(header, body, footer).max_width(388).max_height(f32::from(height));
    settings_modal_overlay_with_escape(base, close, card)
}

pub(super) fn types<'a>(base: View<'a>, sheet: &Sheet, col: u16, i18n: I18n) -> View<'a> {
    let current = sheet.column_types.get(&col).unwrap_or(&Auto);
    let checkbox = match current {
        Checkbox(labels) => labels.clone(),
        _ => CheckboxLabels::default(),
    };
    let choices = match current {
        Choice(options) | MultiChoice(options) => options.clone(),
        _ => {
            vec![(i18n.__("待办").to_owned(), COLORS[1]), (i18n.__("已完成").to_owned(), COLORS[0])]
        }
    };
    let item = |kind: ColumnType, label| {
        let marked = current == &kind;
        let content = row![icon(symbol(&kind), marked), text(i18n.__(label)).size(14)]
            .spacing(8)
            .align_y(Alignment::Center);
        let action = match kind {
            Checkbox(labels) => Action::Checkbox(col, labels),
            Choice(options) => Action::Options(col, false, options),
            MultiChoice(options) => Action::Options(col, true, options),
            other => Action::SetType(col, other),
        };
        button(content)
            .padding([10, 8])
            .width(Length::Fill)
            .style(move |t, s| quiet(t, s, marked))
            .on_press(send(action))
    };
    let body = iced::widget::column![
        row![item(Auto, "自动"), item(Text, "文本")].spacing(6),
        row![item(Number, "数字"), item(Checkbox(checkbox), "复选框")].spacing(6),
        row![item(Date, "日期"), item(Time, "时间")].spacing(6),
        row![item(DateTime, "日期时间"), item(Choice(choices.clone()), "单选")].spacing(6),
        row![item(MultiChoice(choices), "多选"), Space::new().width(Length::Fill)].spacing(6),
        text(i18n.__("自动允许混合输入文本和数字，也会计算以 = 开头的公式。"))
            .size(12)
            .style(settings_muted_text_style),
        text(i18n.__("首行保留为标题，已有内容不会被改写。"))
            .size(12)
            .style(settings_muted_text_style),
    ]
    .spacing(6);
    dialog(
        base,
        format!("{} · {}", char::from(b'A' + col as u8), i18n.__("设置列类型")),
        body.into(),
        None,
        384,
    )
}

pub(super) fn checkbox<'a>(
    base: View<'a>,
    col: u16,
    labels: &CheckboxLabels,
    i18n: I18n,
) -> View<'a> {
    let trimmed = CheckboxLabels {
        checked: labels.checked.trim().to_owned(),
        unchecked: labels.unchecked.trim().to_owned(),
    };
    let distinct = {
        let (yes, no) = table::checkbox_labels(&trimmed, i18n);
        yes != no
    };
    let kind = Checkbox(trimmed);
    let valid = distinct && kind.valid();
    let field =
        |state: bool, glyph, title: &'static str, placeholder: &'static str, value: &str| {
            iced::widget::column![
                row![icon(glyph, state), text(i18n.__(title)).size(13)]
                    .spacing(6)
                    .align_y(Alignment::Center),
                settings_text_input(i18n.__(placeholder), value)
                    .on_input(move |s| send(Action::CheckboxLabel(state, s)))
                    .on_submit_maybe(valid.then(|| send(Action::SetType(col, kind.clone())))),
            ]
            .spacing(6)
        };
    let body = iced::widget::column![
        text(i18n.__("留空时默认显示为“已选”和“未选”。")).size(12).style(settings_muted_text_style),
        field(true, Icon::CheckSquare, "已勾选", "已选", &labels.checked),
        field(false, Icon::Square, "未勾选", "未选", &labels.unchecked),
    ]
    .spacing(10);
    let footer = row![
        button(text(i18n.__("恢复默认")).size(13))
            .padding([7, 8])
            .style(rounded_action_btn_style)
            .on_press_maybe(
                (!labels.is_default())
                    .then(|| send(Action::Checkbox(col, CheckboxLabels::default()))),
            ),
        Space::new().width(Length::Fill),
        button(text(i18n.__("应用")).size(13))
            .padding([7, 18])
            .style(primary_action_btn_style)
            .on_press_maybe(valid.then(|| send(Action::SetType(col, kind)))),
    ];
    dialog(base, i18n.__("复选框").into(), body.into(), Some(footer.into()), 300)
}

pub(in super::super) fn dot([r, g, b]: [u8; 3]) -> View<'static> {
    container(Space::new())
        .width(14)
        .height(14)
        .style(move |_| container::Style {
            background: Some(Color::from_rgb8(r, g, b).into()),
            border: Border { radius: 7.0.into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

pub(super) fn options<'a>(
    base: View<'a>,
    col: u16,
    multiple: bool,
    options: &[(String, [u8; 3])],
    i18n: I18n,
) -> View<'a> {
    let hint = if multiple {
        "点击色点换色，选项名称须唯一且不含逗号。"
    } else {
        "点击色点换色，选项名称须唯一。"
    };
    let mut body =
        iced::widget::column![text(i18n.__(hint)).size(12).style(settings_muted_text_style)]
            .spacing(8);
    for (i, (name, color)) in options.iter().enumerate() {
        let mut changed = options.to_vec();
        let next = COLORS.iter().position(|c| c == color).map_or(0, |n| (n + 1) % COLORS.len());
        changed[i].1 = COLORS[next];
        let mut removed = options.to_vec();
        removed.remove(i);
        body = body.push(
            row![
                button(dot(*color))
                    .padding(8)
                    .style(rounded_action_btn_style)
                    .on_press(send(Action::Options(col, multiple, changed))),
                settings_text_input(i18n.__("选项名称"), name)
                    .on_input(move |s| send(Action::OptionLabel(i, s))),
                button(text("×").size(16))
                    .padding([4, 9])
                    .style(rounded_action_btn_style)
                    .on_press(send(Action::Options(col, multiple, removed)))
            ]
            .align_y(Alignment::Center)
            .spacing(6),
        );
    }
    let mut added = options.to_vec();
    added.push((String::new(), COLORS[options.len() % COLORS.len()]));
    let kind = if multiple { MultiChoice(options.to_vec()) } else { Choice(options.to_vec()) };
    let footer = row![
        button(text(i18n.__("添加选项")).size(13))
            .padding([7, 8])
            .style(rounded_action_btn_style)
            .on_press_maybe(
                (options.len() < 32).then(|| send(Action::Options(col, multiple, added)))
            ),
        Space::new().width(Length::Fill),
        button(text(i18n.__("应用")).size(13))
            .padding([7, 18])
            .style(primary_action_btn_style)
            .on_press_maybe(kind.valid().then(|| send(Action::SetType(col, kind))))
    ];
    dialog(
        base,
        i18n.__(if multiple { "多选" } else { "单选" }).into(),
        body.into(),
        Some(footer.into()),
        (194 + options.len() as u16 * 48).min(520),
    )
}

pub(super) fn multi_picker<'a>(
    base: View<'a>,
    sheet: &Sheet,
    key: u16,
    selected: &BTreeSet<String>,
    i18n: I18n,
) -> View<'a> {
    let MultiChoice(options) = sheet.cell_type(key) else { return base };
    let mut body = iced::widget::column![].spacing(8);
    for (label, color) in options {
        let marked = selected.contains(label.as_str());
        let check = if marked { Icon::CheckSquare } else { Icon::Square };
        body = body.push(
            button(
                row![icon(check, marked), dot(*color), text(label.clone()).size(14)]
                    .align_y(Alignment::Center)
                    .spacing(10),
            )
            .padding([8, 10])
            .width(Length::Fill)
            .style(move |t, s| quiet(t, s, marked))
            .on_press(send(Action::ToggleChoice(label.clone()))),
        );
    }
    let value = table::format_multi_choice(options, selected);
    let footer = row![
        button(text(i18n.__("清空")).size(13))
            .padding([7, 8])
            .style(rounded_action_btn_style)
            .on_press(send(Action::CellValue(String::new()))),
        Space::new().width(Length::Fill),
        button(text(i18n.__("确定")).size(13))
            .padding([7, 18])
            .style(primary_action_btn_style)
            .on_press(send(Action::CellValue(value))),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    dialog(
        base,
        i18n.__("多选").into(),
        body.into(),
        Some(footer.into()),
        (160 + options.len() as u16 * 48).min(520),
    )
}

fn pick(date: NaiveDate, time: NaiveDateTime, instant: bool) -> Message {
    if instant {
        send(Action::CellValue(date.to_string()))
    } else {
        send(Action::Picker(date.and_time(time.time()), date.with_day(1).unwrap()))
    }
}

pub(super) fn picker<'a>(
    base: View<'a>,
    sheet: &Sheet,
    key: u16,
    value: NaiveDateTime,
    month: NaiveDate,
    i18n: I18n,
) -> View<'a> {
    let kind = sheet.cell_type(key);
    let today = Local::now().date_naive();
    let mut body = iced::widget::column![].spacing(12);
    let mut footer = row![
        button(text(i18n.__("清空")).size(13))
            .padding([7, 8])
            .style(rounded_action_btn_style)
            .on_press(send(Action::CellValue(String::new()))),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if !matches!(kind, Choice(_)) {
        footer = footer.push(
            button(text(i18n.__("手动输入")).size(13))
                .padding([7, 8])
                .style(rounded_action_btn_style)
                .on_press(send(Action::ManualInput)),
        );
    }
    footer = footer.push(Space::new().width(Length::Fill));
    if let Choice(options) = kind {
        for (label, color) in options {
            let marked = raw(sheet, key) == label;
            body = body.push(
                button(
                    row![dot(*color), text(label.clone()).size(14)]
                        .align_y(Alignment::Center)
                        .spacing(10),
                )
                .padding([8, 10])
                .width(Length::Fill)
                .style(move |t, s| quiet(t, s, marked))
                .on_press(send(Action::CellValue(label.clone()))),
            );
        }
    }
    if matches!(kind, Date | DateTime) {
        let instant = matches!(kind, Date);
        body = body.push(calendar_month(
            i18n,
            month,
            CalendarSelection { today, start: Some(value.date()), end: Some(value.date()) },
            move |offset| {
                let delta = Months::new(offset.unsigned_abs());
                let next = if offset < 0 {
                    month.checked_sub_months(delta)
                } else {
                    month.checked_add_months(delta)
                };
                send(Action::Picker(value, next.unwrap_or(month)))
            },
            move |day| pick(day, value, instant),
        ));
        footer = footer.push(
            button(text(i18n.__("今天")).size(13))
                .padding([7, 8])
                .style(rounded_action_btn_style)
                .on_press(pick(today, value, instant)),
        );
    }
    if matches!(kind, Time | DateTime) {
        let part = |hour: bool| {
            settings_select(
                0..if hour { 24u32 } else { 60 },
                Some(if hour { value.hour() } else { value.minute() }),
                move |n| {
                    let next = if hour { value.with_hour(n) } else { value.with_minute(n) };
                    send(Action::Picker(next.unwrap_or(value), month))
                },
            )
            .format_labels(|n| format!("{n:02}"))
            .width(88)
            .roomy_menu(true)
            .attached_menu()
        };
        body = body.push(
            row![
                Space::new().width(Length::Fill),
                part(true),
                text(":"),
                part(false),
                Space::new().width(Length::Fill)
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
        let format = if matches!(kind, Time) { "%H:%M" } else { "%Y-%m-%d %H:%M" };
        footer = footer.push(
            button(text(i18n.__("确定")).size(13))
                .padding([7, 10])
                .style(primary_action_btn_style)
                .on_press(send(Action::CellValue(value.format(format).to_string()))),
        );
    }
    let title = match kind {
        Choice(_) => i18n.__("单选").to_owned(),
        Time => i18n.__("时间").to_owned(),
        DateTime => value.date().to_string(),
        Date => i18n.__("日期").to_owned(),
        _ => return base,
    };
    let height = match kind {
        Time => 210,
        Choice(items) => (160 + items.len() as u16 * 52).min(520),
        Date => 436,
        _ => 490,
    };
    dialog(base, title, body.into(), Some(footer.into()), height)
}
