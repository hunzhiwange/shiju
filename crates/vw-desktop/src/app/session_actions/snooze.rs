use chrono::{Datelike, Local, Months, NaiveDate};
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, primary_action_btn_style,
    rounded_action_btn_style, settings_close_button, settings_modal_card, settings_modal_header,
    settings_modal_overlay_with_escape, settings_muted_text_style, settings_segment_button_style,
    settings_text_input_style,
};
use desktop_workspace::views::project::components::session_actions::{Mode, Unit};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Space, button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length, Task};

use super::{Action, App, Edit, Message, SnoozeModal, send};
use crate::app::i18n::I18n;

fn emit(edit: Edit) -> Message {
    send(Action::Edit(edit))
}

pub(super) fn edit(app: &mut App, edit: Edit) -> Task<Message> {
    let Some(modal) = app.navigation_sidebar.snooze_modal.as_mut() else { return Task::none() };
    match edit {
        Edit::Mode(mode) => modal.mode = mode,
        Edit::Date(value) => modal.date = value,
        Edit::Time(value) => modal.time = value,
        Edit::Amount(value) => modal.amount = value,
        Edit::Unit(unit) => modal.unit = unit,
        Edit::Step(step) => {
            let amount = modal.amount.parse::<i32>().unwrap_or(1);
            modal.amount = amount.saturating_add(step).max(1).to_string();
        }
        Edit::Preset(i, value) => {
            if let Some(slot) = modal.presets.get_mut(i) {
                *slot = value;
            }
        }
        Edit::Cancel => app.navigation_sidebar.snooze_modal = None,
        Edit::Submit => {
            if modal.mode == Mode::Presets {
                let Some(presets) = modal.parsed_presets() else { return Task::none() };
                app.navigation_sidebar.custom_sections.snooze_presets = Some(presets);
                app.navigation_sidebar.snooze_modal = None;
                return super::persist(app);
            }
            let Some(delay) = modal.delay() else { return Task::none() };
            let id = modal.session_id.clone();
            return super::update(app, Action::Snooze(id, Some(delay)));
        }
    }
    Task::none()
}

fn field<'a>(
    label: &'static str,
    hint: &str,
    value: &str,
    event: impl Fn(String) -> Edit + 'a,
) -> Element<'a, Message> {
    column![
        text(label).size(13),
        text_input(hint, value)
            .on_input(move |v| emit(event(v)))
            .padding(SETTINGS_CONTROL_PADDING)
            .size(SETTINGS_CONTROL_TEXT_SIZE)
            .style(settings_text_input_style)
            .width(Length::Fill)
    ]
    .width(Length::Fill)
    .spacing(5)
    .into()
}

fn segment(label: &'static str, active: bool, edit: Edit) -> Element<'static, Message> {
    button(text(label).size(13).center().width(Length::Fill))
        .width(Length::Fill)
        .padding([7, 6])
        .style(move |theme, status| settings_segment_button_style(theme, status, active))
        .on_press(emit(edit))
        .into()
}

fn calendar(modal: &SnoozeModal, i18n: I18n) -> Element<'static, Message> {
    let today = Local::now().date_naive();
    let selected = modal.date.parse::<NaiveDate>().unwrap_or(today);
    let first = selected.with_day(1).unwrap_or(today);
    let previous = first
        .checked_sub_months(Months::new(1))
        .filter(|_| first > today)
        .map(|day| day.max(today));
    let next = first.checked_add_months(Months::new(1));
    let step = |label: &'static str, day: Option<NaiveDate>| {
        button(text(label).size(14))
            .padding([4, 10])
            .style(rounded_action_btn_style)
            .on_press_maybe(day.map(|v| emit(Edit::Date(v.to_string()))))
    };
    let title = row![
        step("‹", previous),
        text(first.format("%Y-%m").to_string()).size(14).center().width(Length::Fill),
        step("›", next),
    ]
    .align_y(Alignment::Center);
    let mut weekdays = row![].spacing(3);
    for label in ["一", "二", "三", "四", "五", "六", "日"] {
        weekdays = weekdays.push(
            text(i18n.__(label))
                .size(12)
                .center()
                .width(Length::Fill)
                .style(settings_muted_text_style),
        );
    }
    let mut grid = column![title, weekdays].spacing(4);
    let offset = first.weekday().num_days_from_monday();
    for week in 0..6 {
        let mut line = row![].spacing(3);
        let mut has_day = false;
        for index in 0..7 {
            let number = (week * 7 + index + 1_u32).saturating_sub(offset);
            if let Some(day) = first.with_day(number) {
                has_day = true;
                let active = selected == day;
                line = line.push(
                    button(text(number.to_string()).size(13).center().width(Length::Fill))
                        .width(Length::Fill)
                        .padding([5, 0])
                        .style(move |theme, status| {
                            settings_segment_button_style(theme, status, active)
                        })
                        .on_press_maybe((day >= today).then(|| emit(Edit::Date(day.to_string())))),
                );
            } else {
                line = line.push(Space::new().width(Length::Fill));
            }
        }
        if has_day {
            grid = grid.push(line);
        }
    }
    grid.into()
}

pub(crate) fn overlay<'a>(app: &'a App, root: Element<'a, Message>) -> Element<'a, Message> {
    let Some(modal) = app.navigation_sidebar.snooze_modal.as_ref() else { return root };
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let cancel = emit(Edit::Cancel);
    let header = settings_modal_header(
        text(i18n.__("稍后处理")).size(20),
        settings_close_button(cancel.clone()),
    );
    let tabs = row![
        segment(i18n.__("日期和时间"), modal.mode == Mode::Date, Edit::Mode(Mode::Date)),
        segment(i18n.__("时长"), modal.mode == Mode::Duration, Edit::Mode(Mode::Duration)),
        segment(i18n.__("编辑预设"), modal.mode == Mode::Presets, Edit::Mode(Mode::Presets)),
    ]
    .spacing(4);
    let mut body = column![tabs].spacing(12);
    match modal.mode {
        Mode::Date => {
            body = body
                .push(
                    row![
                        field(i18n.__("日期"), "YYYY-MM-DD", &modal.date, Edit::Date),
                        field(i18n.__("本地时间"), "HH:MM", &modal.time, Edit::Time),
                    ]
                    .spacing(10),
                )
                .push(calendar(modal, i18n));
        }
        Mode::Duration => {
            body = body
                .push(
                    row![
                        button(text("−"))
                            .on_press(emit(Edit::Step(-1)))
                            .padding([6, 12])
                            .style(rounded_action_btn_style),
                        field(i18n.__("时长"), "1", &modal.amount, Edit::Amount),
                        button(text("+"))
                            .on_press(emit(Edit::Step(1)))
                            .padding([6, 12])
                            .style(rounded_action_btn_style),
                    ]
                    .spacing(8)
                    .align_y(Alignment::End),
                )
                .push(
                    row![
                        segment(
                            i18n.__("分钟"),
                            modal.unit == Unit::Minutes,
                            Edit::Unit(Unit::Minutes)
                        ),
                        segment(
                            i18n.__("小时"),
                            modal.unit == Unit::Hours,
                            Edit::Unit(Unit::Hours)
                        ),
                        segment(i18n.__("天"), modal.unit == Unit::Days, Edit::Unit(Unit::Days)),
                    ]
                    .spacing(4),
                );
        }
        Mode::Presets => {
            for (i, label) in
                ["短延后（小时）", "长延后（小时）", "今晚的时间", "明天和下周一的时间"]
                    .into_iter()
                    .enumerate()
            {
                body = body.push(field(
                    i18n.__(label),
                    if i < 2 { "1" } else { "HH:MM" },
                    &modal.presets[i],
                    move |value| Edit::Preset(i, value),
                ));
            }
        }
    }
    let editing = modal.mode == Mode::Presets;
    let deadline = modal.delay().and_then(|delay| delay.deadline(Local::now(), Default::default()));
    let valid = if editing { modal.parsed_presets().is_some() } else { deadline.is_some() };
    let hint = if let Some(ms) =
        deadline.and_then(|ms| chrono::DateTime::from_timestamp_millis(ms as i64))
    {
        format!("{}   {}", i18n.__("返回时间"), ms.with_timezone(&Local).format("%Y-%m-%d %H:%M"))
    } else if editing {
        i18n.__("小时数须为递增的正整数，时间使用 24 小时制").to_owned()
    } else {
        i18n.__("请选择有效的未来时间").to_owned()
    };
    body = body.push(text(hint).size(12).style(settings_muted_text_style));
    let body = container(
        scrollable(container(body).width(Length::Fill).padding([0, 7]))
            .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4))),
    )
    .max_height((app.window_size.1 - 175.0).clamp(90.0, 420.0));
    let footer = row![
        Space::new().width(Length::Fill),
        button(text(i18n.__("取消")).size(13))
            .padding([9, 14])
            .style(rounded_action_btn_style)
            .on_press(cancel.clone()),
        button(text(if editing { i18n.__("保存") } else { i18n.__("稍后处理") }).size(13))
            .padding([9, 14])
            .style(primary_action_btn_style)
            .on_press_maybe(valid.then(|| emit(Edit::Submit))),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let card =
        settings_modal_card(column![header, body, footer].spacing(14)).width(Length::Fixed(460.0));
    settings_modal_overlay_with_escape(root, cancel, container(card).padding(12))
}
