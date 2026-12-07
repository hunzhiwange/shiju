use super::style::{PANEL_INSET, SCROLL_INSET, muted_icon, quiet_action};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use chrono::{Datelike, Days, Local, NaiveDate, Weekday};
use desktop_assets::assets::Icon;
use desktop_task_board::board::{task_status_marker, task_title, task_title_color};
use desktop_task_board::detail::time_tracking::{duration, work_log_description, work_log_type_label};
use desktop_task_board::task_type;
use desktop_task_board::work_log::{Entry, Event, State};
use desktop_task_model::Task;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::{
    icon_svg, primary_action_btn_style, settings_muted_text_style,
};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::{
    Space, button, column, container, hover, responsive, row, scrollable, stack, svg, text, tooltip,
};
use iced::{Alignment, Border, Color, Element, Font, Length, Padding, Theme};
use std::cmp::Reverse;

pub(super) mod delete;
pub(super) mod editor;

const RECENT_WIDTH: f32 = 178.0;
const LANE_MIN_WIDTH: f32 = 104.0;
const CALENDAR_GUTTER: f32 = 2.0 * SCROLL_INSET;
const BODY_GAP: f32 = 10.0;
const RECENT_LIMIT: usize = 12;
const WEEKDAYS: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
const MONTHS: [&str; 12] = [
    "一月",
    "二月",
    "三月",
    "四月",
    "五月",
    "六月",
    "七月",
    "八月",
    "九月",
    "十月",
    "十一月",
    "十二月",
];

pub(super) fn view<'a>(app: &'a App, state: &'a State) -> Element<'a, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let today = Local::now().date_naive();
    let week_end = state.week_start + Days::new(6);
    let current_week = (state.week_start..=week_end).contains(&today);
    let default_date = if current_week { today } else { state.week_start };
    let tasks = recent_tasks(app);
    responsive(move |size| {
        let inset = if size.width < 600.0 { 12.0 } else { PANEL_INSET };
        let available_width = (size.width - inset * 2.0).max(0.0);
        let add = (!tasks.is_empty()).then(|| add_message(default_date, None));
        let header = header(i18n, add.clone(), available_width < 330.0, state.loading);
        let nav = week_navigation(i18n, state.week_start, week_end, current_week);
        let totals = totals(i18n, state);
        let controls: Element<'_, Message> = if available_width < 740.0 {
            column![nav, totals].spacing(9).into()
        } else {
            row![nav, Space::new().width(Length::Fill), totals]
                .spacing(12)
                .align_y(Alignment::Center)
                .into()
        };
        let side_rail =
            available_width >= RECENT_WIDTH + BODY_GAP + 7.0 * LANE_MIN_WIDTH + CALENDAR_GUTTER;
        let calendar = calendar(
            i18n,
            state,
            today,
            add.is_some(),
            if side_rail { available_width - RECENT_WIDTH - BODY_GAP } else { available_width },
        );
        let recent = recent_rail(i18n, &tasks, default_date, side_rail);
        let body: Element<'_, Message> = if side_rail {
            row![recent, calendar].spacing(BODY_GAP).width(Length::Fill).height(Length::Fill).into()
        } else if tasks.is_empty() {
            calendar
        } else {
            column![recent, calendar]
                .spacing(BODY_GAP)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        };

        let mut layout = column![header, controls].spacing(12).width(Length::Fill);
        if let Some(error) = &state.error {
            let notice = row![
                icon_svg(Icon::XCircle, 15.0).style(muted_icon),
                SingleLineLabel::new(i18n.__("无法读取工时记录").to_owned(), 12.0),
                button(text(i18n.__("重试")).size(12))
                    .padding([4, 8])
                    .style(quiet_action)
                    .on_press(message(Event::Reload)),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            layout = layout.push(dark_tooltip(
                container(notice).width(Length::Fill).padding([3, 8]).style(error_surface),
                error.as_str(),
            ));
        } else if state.loading {
            layout = layout
                .push(text(i18n.__("正在读取工时记录…")).size(12).style(settings_muted_text_style));
        }

        container(layout.push(body).height(Length::Fill))
            .padding([12.0, inset])
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    })
    .into()
}

fn recent_tasks(app: &App) -> Vec<&Task> {
    let board = &app.task_board;
    let mut tasks = board
        .task_board_tasks
        .iter()
        .filter(|task| !task.deleted && !task.archived)
        .collect::<Vec<_>>();
    tasks.sort_by_key(|task| {
        Reverse((
            board.work_viewed_at_ms.get(&task.id).copied(),
            task.updated_at_ms,
            task.created_at_ms,
        ))
    });
    tasks
}

fn header(
    i18n: I18n,
    add: Option<Message>,
    compact: bool,
    loading: bool,
) -> Element<'static, Message> {
    let heading_icon = container(icon_svg(Icon::Clock, 17.0).style(muted_icon))
        .center(32)
        .style(|theme: &Theme| outlined_surface(theme, 0.05, 8.0));
    // The title glyphs sit slightly above the center of their line box.
    let heading_title =
        container(SingleLineLabel::new(i18n.__("工时记录").to_owned(), 20.0).font(semibold()))
            .width(Length::Fill)
            .padding(Padding::ZERO.top(4));
    let mut add_label =
        row![icon_svg(Icon::Plus, 14.0).style(primary_icon)].spacing(5).align_y(Alignment::Center);
    if !compact {
        add_label = add_label.push(text(i18n.__("记录工时")).size(13).font(semibold()));
    }
    let add_button =
        button(add_label).padding([8, 10]).style(primary_action_btn_style).on_press_maybe(add);
    let add_button: Element<'_, Message> =
        if compact { dark_tooltip(add_button, i18n.__("记录工时")) } else { add_button.into() };
    row![
        heading_icon,
        heading_title,
        add_button,
        icon_button(
            Icon::ArrowClockwise,
            15.0,
            i18n.__("刷新"),
            (!loading).then_some(Event::Reload)
        ),
        icon_button(Icon::X, 16.0, i18n.__("返回工作"), Some(Event::Close)),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .into()
}

fn week_navigation(
    i18n: I18n,
    start: NaiveDate,
    end: NaiveDate,
    current_week: bool,
) -> Element<'static, Message> {
    let crosses_year = start.year() != end.year();
    let end_format = if crosses_year { "%Y-%m-%d" } else { "%m-%d" };
    let range = format!("{} – {}", start.format("%Y-%m-%d"), end.format(end_format));
    let arrows = container(
        row![
            icon_button(Icon::ChevronLeft, 13.0, i18n.__("上一周"), Some(Event::ShiftWeek(-1))),
            text(range).size(13).font(semibold()).center().width(Length::Fill),
            icon_button(Icon::ChevronRight, 13.0, i18n.__("下一周"), Some(Event::ShiftWeek(1))),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding(2)
    .width(if crosses_year { 228 } else { 196 })
    .style(|theme: &Theme| outlined_surface(theme, 0.028, 8.0));
    let this_week = button(text(i18n.__("回到本周")).size(12))
        .padding([7, 9])
        .style(quiet_action)
        .on_press_maybe((!current_week).then(|| message(Event::ThisWeek)));
    row![arrows, this_week].spacing(5).align_y(Alignment::Center).wrap().vertical_spacing(4).into()
}

fn totals(i18n: I18n, state: &State) -> Element<'static, Message> {
    let week_seconds = state
        .data
        .as_ref()
        .map(|data| data.entries.iter().map(|entry| entry.log.spent_seconds()).sum());
    let mut metrics = row![metric(i18n.__("周合计"), week_seconds, true)].spacing(6);
    if let Some(data) = &state.data {
        for month in &data.months {
            metrics = metrics.push(metric(
                i18n.__(MONTHS[month.month.month0() as usize]),
                Some(month.seconds),
                false,
            ));
        }
    }
    metrics.wrap().vertical_spacing(6).into()
}

fn metric(title: &'static str, seconds: Option<u64>, primary: bool) -> Element<'static, Message> {
    let value = seconds.map(duration).unwrap_or_else(|| "—".into());
    container(
        column![
            text(title).size(11).style(settings_muted_text_style),
            text(value).size(16).font(semibold()).wrapping(text::Wrapping::WordOrGlyph),
        ]
        .spacing(3),
    )
    .padding([8, 12])
    .width(128)
    .style(move |theme| {
        if primary {
            container::Style {
                background: Some(theme.palette().primary.scale_alpha(0.09).into()),
                ..outlined_surface(theme, 0.0, 7.0)
            }
        } else {
            outlined_surface(theme, 0.025, 7.0)
        }
    })
    .into()
}

fn calendar<'a>(
    i18n: I18n,
    state: &'a State,
    today: NaiveDate,
    can_add: bool,
    available_width: f32,
) -> Element<'a, Message> {
    let lane_width = ((available_width - CALENDAR_GUTTER) / 7.0).max(LANE_MIN_WIDTH);
    let width = lane_width * 7.0 + CALENDAR_GUTTER;
    let mut headers = row![];
    let mut backgrounds = row![].height(Length::Fill);
    let mut contents = row![];
    for (index, weekday) in WEEKDAYS.into_iter().enumerate() {
        let date = state.week_start + Days::new(index as u64);
        let is_today = date == today;
        let weekend = matches!(date.weekday(), Weekday::Sat | Weekday::Sun);
        let entries = state
            .data
            .as_ref()
            .map(|data| data.entries.iter().filter(|entry| entry.date == date).collect::<Vec<_>>());
        let seconds = entries
            .as_ref()
            .map(|entries| entries.iter().map(|entry| entry.log.spent_seconds()).sum());
        headers =
            headers.push(day_header(i18n, weekday, date, is_today, weekend, seconds, lane_width));
        backgrounds = backgrounds.push(
            container(Space::new())
                .width(lane_width)
                .height(Length::Fill)
                .style(move |theme| lane_surface(theme, is_today, weekend)),
        );
        let cards = column(
            entries.into_iter().flatten().map(|entry| log_card(i18n, entry, !state.loading)),
        )
        .push(day_add(i18n, date, can_add))
        .spacing(6)
        .width(Length::Fill);
        contents = contents.push(container(cards).width(lane_width).padding([7, 5]));
    }
    let backgrounds = container(backgrounds).padding([0.0, SCROLL_INSET]).height(Length::Fill);
    let scroller = scrollable(container(contents).padding([0.0, SCROLL_INSET]))
        .direction(scrollable::Direction::Vertical(scrollbar()))
        .width(Length::Fill)
        .height(Length::Fill);
    // Keep the day backgrounds and headers fixed as the entries scroll vertically.
    let body = stack([backgrounds.into(), scroller.into()]).width(width).height(Length::Fill);
    let sheet = column![container(headers).padding([0.0, SCROLL_INSET]), body]
        .width(width)
        .height(Length::Fill);
    let sheet: Element<'_, Message> = if width > available_width + 0.5 {
        scrollable(sheet)
            .direction(scrollable::Direction::Horizontal(scrollbar()))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        sheet.into()
    };
    container(sheet)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|theme| outlined_surface(theme, 0.022, 9.0))
        .clip(true)
        .into()
}

fn day_header(
    i18n: I18n,
    weekday: &'static str,
    date: NaiveDate,
    is_today: bool,
    weekend: bool,
    seconds: Option<u64>,
    width: f32,
) -> Element<'static, Message> {
    let mut day_name = row![text(i18n.__(weekday)).size(11).style(settings_muted_text_style)]
        .align_y(Alignment::Center)
        .spacing(5);
    if is_today {
        let indicator =
            container(Space::new()).width(6).height(6).style(|theme: &Theme| container::Style {
                background: Some(theme.palette().primary.into()),
                border: iced::border::rounded(3),
                ..Default::default()
            });
        day_name = day_name.push(indicator);
    }
    let date_label = text(date.format("%m/%d").to_string()).size(18).font(semibold());
    let name: Element<'_, Message> =
        if is_today { dark_tooltip(day_name, i18n.__("今天")) } else { day_name.into() };
    container(column![name, date_label, total_label(seconds, 12.0)].spacing(3))
        .width(width)
        .padding([8, 8])
        .style(move |theme| header_surface(theme, is_today, weekend))
        .into()
}

fn log_card(i18n: I18n, entry: &Entry, enabled: bool) -> Element<'_, Message> {
    let can_delete = enabled && entry.log.can_manage;
    let title = SingleLineLabel::new(entry.task_title.clone(), 12.0).font(semibold());
    let mut card = column![
        container(SingleLineLabel::new(entry.task_id.clone(), 10.0))
            .padding(Padding::ZERO.right(if can_delete { 20 } else { 0 })),
        title,
    ]
    .spacing(4)
    .width(Length::Fill);
    let description = work_log_description(i18n, &entry.log);
    if !description.is_empty() {
        card = card.push(SingleLineLabel::new(description.to_owned(), 11.0));
    }
    let amount = container(text(duration(entry.log.spent_seconds())).size(11).font(semibold()))
        .padding([2, 5])
        .style(|theme: &Theme| container::Style {
            background: Some(theme.palette().primary.scale_alpha(0.10).into()),
            border: iced::border::rounded(4),
            ..Default::default()
        });
    card = card.push(
        row![
            text(work_log_type_label(i18n, &entry.log)).size(10).style(settings_muted_text_style),
            container(amount).align_right(Length::Fill),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    );
    let card: Element<'_, Message> = if can_delete && !entry.archived {
        button(card)
            .width(Length::Fill)
            .padding([6, 6])
            .style(entry_button)
            .on_press(message(Event::Edit {
                task_id: entry.task_id.clone(),
                log_id: entry.log.id.clone(),
            }))
            .into()
    } else {
        dark_tooltip(
            container(card).width(Length::Fill).padding([6, 6]).style(entry_surface),
            entry.task_title.as_str(),
        )
    };
    if can_delete {
        let remove = dark_tooltip(
            button(
                icon_svg(Icon::Trash, 12.0)
                    .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().danger) }),
            )
            .padding(4)
            .style(quiet_action)
            .on_press(message(Event::RequestDelete {
                task_id: entry.task_id.clone(),
                log_id: entry.log.id.clone(),
            })),
            i18n.__("删除工时记录"),
        );
        hover(
            card,
            container(remove).align_right(Length::Fill).padding(Padding::ZERO.top(2).right(3)),
        )
    } else {
        card
    }
}

fn day_add(i18n: I18n, date: NaiveDate, enabled: bool) -> Element<'static, Message> {
    dark_tooltip(
        button(container(icon_svg(Icon::Plus, 14.0).style(muted_icon)).center(Length::Fill))
            .width(Length::Fill)
            .height(28)
            .padding([3, 6])
            .style(|theme, status| {
                let mut style = quiet_action(theme, status);
                style.border.width = 1.0;
                style.border.color = theme.palette().text.scale_alpha(0.09);
                style
            })
            .on_press_maybe(enabled.then(|| add_message(date, None))),
        i18n.__("记录工时"),
    )
}

fn recent_rail<'a>(
    i18n: I18n,
    tasks: &[&Task],
    date: NaiveDate,
    side_rail: bool,
) -> Element<'a, Message> {
    let heading = row![
        icon_svg(Icon::Clipboard, 14.0).style(muted_icon),
        text(i18n.__("最近任务")).size(12).font(semibold()),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let cards =
        || tasks.iter().take(RECENT_LIMIT).map(|task| recent_task(i18n, task, date, side_rail));
    if !side_rail {
        return column![
            heading,
            scrollable(row(cards()).spacing(6))
                .direction(scrollable::Direction::Horizontal(scrollbar()))
                .width(Length::Fill)
                .height(50),
        ]
        .spacing(5)
        .into();
    }
    let content: Element<'_, Message> = if tasks.is_empty() {
        container(text(i18n.__("暂无最近任务")).size(12).style(settings_muted_text_style))
            .padding([8, 10])
            .into()
    } else {
        scrollable(container(column(cards()).spacing(4)).padding([0.0, SCROLL_INSET]))
            .direction(scrollable::Direction::Vertical(scrollbar()))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };
    container(column![container(heading).padding([10, 10]), content].width(Length::Fill))
        .width(RECENT_WIDTH)
        .height(Length::Fill)
        .style(|theme| outlined_surface(theme, 0.022, 9.0))
        .into()
}

fn recent_task(
    i18n: I18n,
    task: &Task,
    date: NaiveDate,
    side_rail: bool,
) -> Element<'static, Message> {
    let title = task_title(task);
    let label = column![
        SingleLineLabel::new(title.clone(), 11.0).font(semibold()).color_maybe(task_title_color(task)),
        container(SingleLineLabel::new(task.id.clone(), 10.0)).style(muted_surface),
    ]
    .width(Length::Fill)
    .spacing(2);
    dark_tooltip(
        button(
            row![
                task_type::icon(task.task_type),
                task_status_marker(task.status),
                label,
                icon_svg(Icon::Plus, 12.0).style(muted_icon),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .width(if side_rail { Length::Fill } else { Length::Fixed(154.0) })
        .padding([5, 6])
        .style(entry_button)
        .on_press(add_message(date, Some(task.id.clone()))),
        format!(
            "{} · {} · {title}",
            i18n.__("记录工时"),
            task_type::label(i18n, task.task_type),
        ),
    )
}

fn message(event: Event) -> Message {
    TaskBoardMessage::WorkLog(event).into()
}

fn add_message(date: NaiveDate, task_id: Option<String>) -> Message {
    message(Event::Add { date, task_id })
}

fn scrollbar() -> scrollable::Scrollbar {
    scrollable::Scrollbar::new().width(4).scroller_width(4)
}

fn semibold() -> Font {
    Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT }
}

fn total_label(seconds: Option<u64>, font_size: f32) -> Element<'static, Message> {
    let value = seconds.map(duration).unwrap_or_else(|| "—".into());
    let label = SingleLineLabel::new(value.clone(), font_size).font(semibold());
    if value.len() > 10 { dark_tooltip(label, value) } else { label.into() }
}

fn icon_button(
    icon: Icon,
    size: f32,
    label: &'static str,
    event: Option<Event>,
) -> Element<'static, Message> {
    dark_tooltip(
        button(icon_svg(icon, size).style(muted_icon))
            .padding([6, 7])
            .style(quiet_action)
            .on_press_maybe(event.map(message)),
        label,
    )
}

fn dark_tooltip<'a>(
    target: impl Into<Element<'a, Message>>,
    label: impl text::IntoFragment<'a>,
) -> Element<'a, Message> {
    tooltip(
        target,
        container(text(label).size(12).wrapping(text::Wrapping::WordOrGlyph))
            .max_width(320)
            .padding([5, 8])
            .style(tooltip_dark_style),
        tooltip::Position::Bottom,
    )
    .gap(5)
    .padding(0)
    .into()
}

fn primary_icon(_: &Theme, _: svg::Status) -> svg::Style {
    svg::Style { color: Some(Color::WHITE) }
}

fn muted_surface(theme: &Theme) -> container::Style {
    container::Style { text_color: settings_muted_text_style(theme).color, ..Default::default() }
}

fn outlined_surface(theme: &Theme, tint: f32, radius: f32) -> container::Style {
    let ink = theme.palette().text;
    container::Style {
        background: Some(ink.scale_alpha(tint).into()),
        border: Border { color: ink.scale_alpha(0.11), width: 1.0, radius: radius.into() },
        ..Default::default()
    }
}

fn lane_surface(theme: &Theme, today: bool, weekend: bool) -> container::Style {
    let palette = theme.palette();
    let background = match (today, weekend) {
        (true, _) => palette.primary.scale_alpha(0.044),
        (false, true) => palette.text.scale_alpha(0.024),
        _ => Color::TRANSPARENT,
    };
    container::Style {
        background: Some(background.into()),
        border: Border { width: 1.0, color: palette.text.scale_alpha(0.045), ..Default::default() },
        ..Default::default()
    }
}

fn header_surface(theme: &Theme, today: bool, weekend: bool) -> container::Style {
    let palette = theme.palette();
    container::Style {
        background: Some(if today {
            palette.primary.scale_alpha(0.13).into()
        } else {
            palette.text.scale_alpha(if weekend { 0.045 } else { 0.023 }).into()
        }),
        ..lane_surface(theme, today, weekend)
    }
}

fn entry_surface(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(theme.palette().background.into()),
        ..outlined_surface(theme, 0.0, 7.0)
    }
}

fn entry_button(theme: &Theme, status: button::Status) -> button::Style {
    let surface = entry_surface(theme);
    let interactive = quiet_action(theme, status);
    button::Style {
        background: interactive.background.or(surface.background),
        border: surface.border,
        ..interactive
    }
}

fn error_surface(theme: &Theme) -> container::Style {
    let danger = theme.extended_palette().danger.base.color;
    container::Style {
        background: Some(danger.scale_alpha(0.06).into()),
        border: Border { color: danger.scale_alpha(0.32), width: 1.0, radius: 7.0.into() },
        ..Default::default()
    }
}
