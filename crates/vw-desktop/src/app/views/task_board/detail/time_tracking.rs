use super::{
    TextBlock, TextRow, activity_author, discussion, event, field, heading, icon, muted,
    muted_icon, quiet_action,
};
use crate::app::i18n::I18n;
use crate::app::{App, Message};
use chrono::Local;
use desktop_assets::assets::Icon;
use desktop_settings_cron::system_settings_cron::date_time::{
    DateTimePicker, PickerEvent, time_controls,
};
use desktop_settings_cron::system_settings_cron::{CalendarSelection, calendar_month};
use desktop_task_board::detail::time_tracking::{
    Draft, Editor, Event, FIRST_INPUT_ID, Input, LogDraft, Overlay, RemainingMode, TrackingDraft,
    duration, time_input, work_log_description, work_log_type_label,
};
use desktop_task_board::detail::{Event as DetailEvent, State};
use desktop_task_model::Task;
use desktop_ui_controls::selectable_text::markdown_selection::selectable_titled_text;
use desktop_ui_controls::system_settings_common::help::{
    settings_hover_help, settings_interactive_hover_help,
};
use desktop_ui_controls::system_settings_common::icons::icon_btn_svg_style;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, icon_svg, primary_action_btn_style, rounded_action_btn_style,
    settings_close_button, settings_error_banner, settings_field_label,
    settings_flexible_row_with_label, settings_modal_card_style, settings_modal_header,
    settings_modal_layout, settings_modal_overlay,
    settings_modal_overlay_with_escape_and_backdrop_dismiss, settings_tab_button,
    settings_text_editor, settings_text_input, with_settings_modal_escape,
};
use iced::widget::{
    Column, Space, Svg, TextInput, button, column, container, hover, progress_bar, responsive, row,
    scrollable, svg, text,
};
use iced::{Alignment, Background, Element, Length, Theme};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskTimeTracking as Tracking, AgentSchedulerTaskWorkLog as WorkLog,
};

const ACTION_SIZE: u32 = 26;
const LOG_ACTION_GAP: u32 = 3;
const LOG_ENTRY_PADDING: [u16; 2] = [10, 12];

pub(super) fn section<'a>(i18n: I18n, state: &State, editable: bool) -> Element<'a, Message> {
    let available = editable && state.data.is_some();
    let header = row![
        heading(i18n.__("时间追踪"), 14).width(Length::Fill),
        action(edit_icon(), i18n.__("编辑时间追踪"), available, Event::EditTracking),
        action(icon(Icon::Plus), i18n.__("记录工时"), available, Event::AddLog),
    ]
    .spacing(3)
    .align_y(Alignment::Center);
    let content = column![header].spacing(7).width(Length::Fill);
    let Some(detail) = &state.data else { return content.into() };
    let tracking = &detail.collaboration.time_tracking;
    let start = time_input(tracking.started_at_ms);
    let end = time_input(tracking.ended_at_ms);
    let display_time = |value: String| if value.is_empty() { "—".into() } else { value };
    let spent = tracking.work_logs.iter().map(WorkLog::spent_seconds).sum::<u64>();
    let estimate = tracking.estimate_seconds();
    let remaining = tracking.remaining_seconds();
    let scale = spent
        .saturating_add(remaining.unwrap_or_default())
        .max(estimate.unwrap_or_default())
        .max(1);

    let selection = TextBlock::default();
    let content = content
        .push(field(&selection.row(), i18n.__("开始时间"), display_time(start)))
        .push(field(&selection.row(), i18n.__("结束时间"), display_time(end)))
        .push(meter(i18n, &selection.row(), "预估时间", estimate, scale, progress_bar::primary))
        .push(meter(i18n, &selection.row(), "剩余时间", remaining, scale, progress_bar::warning))
        .push(meter(
            i18n,
            &selection.row(),
            "已登记工时",
            Some(spent),
            scale,
            progress_bar::success,
        ));
    selection.view(i18n, content)
}

fn meter<'a>(
    i18n: I18n,
    selected: &TextRow,
    label: &'static str,
    seconds: Option<u64>,
    scale: u64,
    style: fn(&Theme) -> progress_bar::Style,
) -> Element<'a, Message> {
    let value = seconds.map(|seconds| duration_label(i18n, seconds)).unwrap_or_else(|| "—".into());
    let amount = seconds.unwrap_or_default() as f32;
    container(
        column![
            row![
                selected.muted(i18n.__(label), 12.0, Length::Fill),
                selected.text(value, 12.0, Length::Shrink)
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            progress_bar(0.0..=scale as f32, amount).girth(4).style(style),
        ]
        .spacing(4),
    )
    .padding([1, 7])
    .width(Length::Fill)
    .into()
}

pub(super) fn add_button(i18n: I18n, enabled: bool) -> Element<'static, Message> {
    button(
        row![icon(Icon::Plus), text(i18n.__("记录工时")).size(13)]
            .spacing(5)
            .align_y(Alignment::Center),
    )
    .padding([6, 9])
    .style(rounded_action_btn_style)
    .on_press_maybe(enabled.then(|| message(Event::AddLog)))
    .into()
}

pub(super) fn entry<'a>(
    app: &'a App,
    i18n: I18n,
    log: &'a WorkLog,
    task: &Task,
    selection: &TextBlock,
) -> Element<'a, Message> {
    let author = if log.agent_run_id.is_some() {
        log.author.as_str()
    } else {
        activity_author(app, i18n, &log.author)
    };
    let state = &app.task_board.detail;
    let date = time_input(Some(log.created_at_ms));
    let selected = selection.row();
    let metadata = row![
        selected.heading(author, 13.0, Length::Shrink),
        selected.muted(work_log_type_label(i18n, log), 12.0, Length::Shrink),
        selected.muted(date, 12.0, Length::Shrink),
    ]
    .spacing(7)
    .align_y(Alignment::Center)
    .extend(log.edited_at_ms.map(|_| selected.muted(i18n.__("已编辑"), 12.0, Length::Shrink)))
    .width(Length::Fill);
    let can_manage = log.can_manage && !task.deleted;
    let action_width = if task.archived { ACTION_SIZE } else { 2 * ACTION_SIZE + LOG_ACTION_GAP };
    let header = row![discussion::avatar_with_size(author, 24), metadata.wrap()]
        .extend(can_manage.then(|| Space::new().width(action_width).height(ACTION_SIZE).into()))
        .spacing(8)
        .align_y(Alignment::Center);
    let selected = selection.row();
    let mut work = column![
        row![
            selected.heading(duration_label(i18n, log.spent_seconds()), 15.0, Length::Shrink),
            selected.muted(i18n.__("工作开始时间"), 12.0, Length::Shrink),
            selected.muted(time_input(Some(log.started_at_ms)), 12.0, Length::Shrink),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .wrap()
    ]
    .spacing(6);
    let description = work_log_description(i18n, log);
    if !description.is_empty() {
        work = work.push(selection.row().formatted(
            description,
            13.0,
            Length::Shrink,
            iced::Font::DEFAULT,
            1.45.into(),
        ));
    }
    let card = container(
        column![header, container(work).padding(iced::Padding::ZERO.left(32))].spacing(7),
    )
    .padding(LOG_ENTRY_PADDING)
    .width(Length::Fill)
    .style(super::surface);
    if !can_manage {
        return card.into();
    }

    let enabled = !state.write_pending();
    let mut actions = row![].spacing(LOG_ACTION_GAP);
    if !task.archived {
        actions = actions.push(action(
            edit_icon(),
            i18n.__("编辑工作日志"),
            enabled,
            Event::EditLog(log.id.clone()),
        ));
    }
    let trash = icon_svg(Icon::Trash, 12.0)
        .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().danger) });
    let actions = actions.push(action(
        trash,
        i18n.__("删除工作日志"),
        enabled,
        Event::RequestDelete(log.id.clone()),
    ));
    hover(card, container(actions).align_right(Length::Fill).padding(LOG_ENTRY_PADDING))
}

pub(super) fn modal<'a>(
    app: &'a App,
    i18n: I18n,
    task: &Task,
    editor: &'a Editor,
) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let pending = state.write_pending();
    let enabled = !pending && !task.archived && !task.deleted;
    let close = message(Event::Close);
    let (title, submit, height, form) = match &editor.draft {
        Draft::Tracking(draft) => {
            ("编辑时间追踪", "保存", 390.0, tracking_form(i18n, draft, enabled))
        }
        Draft::Log(draft) => (
            if draft.is_edit() { "编辑工作日志" } else { "记录工时" },
            if draft.is_edit() { "保存" } else { "记录" },
            500.0,
            work_log_form(
                i18n,
                draft,
                state.data.as_ref().map(|data| &data.collaboration.time_tracking),
                enabled,
            ),
        ),
    };
    let body = column![form]
        .spacing(12)
        .extend(editor.error.map(|error| settings_error_banner(i18n.__(error))));
    let mut header_actions = row![].spacing(8).align_y(Alignment::Center);
    if matches!(&editor.draft, Draft::Tracking(_)) {
        header_actions = header_actions.push(settings_hover_help(
            column![
                heading(i18n.__("预估时间"), 13),
                muted(duration_hint(i18n)).wrapping(text::Wrapping::WordOrGlyph),
                heading(i18n.__("剩余时间"), 13),
                muted(i18n.__("留空时按预估和已登记工时计算"))
                    .wrapping(text::Wrapping::WordOrGlyph),
            ]
            .spacing(6)
            .into(),
        ));
    }
    let header = settings_modal_header(
        heading(i18n.__(title), 18),
        header_actions.push(settings_close_button(close.clone())),
    );
    let footer = row![
        Space::new().width(Length::Fill),
        button(text(i18n.__("取消")).size(13))
            .padding([8, 14])
            .style(rounded_action_btn_style)
            .on_press_maybe((!pending).then(|| close.clone())),
        button(text(i18n.__(if pending { "保存中…" } else { submit })).size(13))
            .padding([8, 14])
            .style(primary_action_btn_style)
            .on_press_maybe(enabled.then(|| message(Event::Save))),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let card = settings_modal_layout(header, body, Some(footer.into()))
        .width(Length::Fill)
        .max_width(600)
        .height(height);
    let modal =
        with_settings_modal_escape(settings_modal_overlay(None, close.clone(), card), close);
    match &editor.overlay {
        Some(Overlay::DatePicker(field, picker)) => {
            let label = match (&editor.draft, field) {
                (Draft::Log(_), _) => "工作开始时间",
                (_, Input::End) => "结束时间",
                _ => "开始时间",
            };
            date_picker(i18n, i18n.__(label), picker, modal)
        }
        None => modal,
    }
}

fn tracking_form<'a>(i18n: I18n, draft: &'a TrackingDraft, enabled: bool) -> Element<'a, Message> {
    time_form(move |wide| {
        let start = date_control(
            i18n,
            Input::Start,
            input(Input::Start, "YYYY-MM-DD HH:mm", &draft.start, enabled).id(FIRST_INPUT_ID),
            enabled,
        );
        let end = date_control(
            i18n,
            Input::End,
            input(Input::End, "YYYY-MM-DD HH:mm", &draft.end, enabled),
            enabled,
        );
        let estimate = input(Input::Estimate, "1h 30m", &draft.estimate, enabled);
        let remaining = input(Input::Remaining, "1h 30m", &draft.remaining, enabled);
        column![
            form_row(i18n.__("开始时间"), start, wide),
            form_row(i18n.__("结束时间"), end, wide),
            form_row(i18n.__("预估时间"), estimate, wide),
            form_row(i18n.__("剩余时间"), remaining, wide),
        ]
    })
}

fn work_log_form<'a>(
    i18n: I18n,
    draft: &'a LogDraft,
    tracking: Option<&Tracking>,
    enabled: bool,
) -> Element<'a, Message> {
    let remaining = tracking.and_then(Tracking::remaining_seconds);
    time_form(move |wide| {
        let spent_label = row![settings_field_label(i18n.__("工时")), work_log_help(i18n)]
            .spacing(4)
            .align_y(Alignment::Center);
        let spent = input(Input::Spent, "1h 30m", &draft.spent, enabled).id(FIRST_INPUT_ID);
        let start = date_control(
            i18n,
            Input::Start,
            input(Input::Start, "YYYY-MM-DD HH:mm", &draft.start, enabled),
            enabled,
        );
        let mut description = settings_text_editor(&draft.description).height(112);
        if enabled {
            description = description.on_action(|action| message(Event::Description(action)));
        }
        let description = desktop_ui_controls::selectable_text::with_text_area_menu(
            i18n, &draft.description, description,
        );
        column![
            form_row_with_label(spent_label, spent, wide),
            form_row(i18n.__("工作开始时间"), start, wide),
            form_row(
                i18n.__("剩余时间"),
                remaining_adjustment(i18n, draft, remaining, enabled),
                wide,
            ),
            form_row(i18n.__("工作描述"), description, wide),
        ]
    })
}

fn time_form<'a>(fields: impl Fn(bool) -> Column<'a, Message> + 'a) -> Element<'a, Message> {
    responsive(move |size| fields(size.width >= 400.0).spacing(14).width(Length::Fill).into())
        .height(Length::Shrink)
        .into()
}

fn form_row<'a>(
    label: &'static str,
    control: impl Into<Element<'a, Message>>,
    wide: bool,
) -> Element<'a, Message> {
    form_row_with_label(
        settings_field_label(label).wrapping(text::Wrapping::WordOrGlyph),
        control,
        wide,
    )
}

fn form_row_with_label<'a>(
    label: impl Into<Element<'a, Message>>,
    control: impl Into<Element<'a, Message>>,
    wide: bool,
) -> Element<'a, Message> {
    let label = label.into();
    if wide {
        settings_flexible_row_with_label(container(label).width(132), 420.0, control)
            .padding(0)
            .into()
    } else {
        column![label, control.into()].spacing(6).width(Length::Fill).into()
    }
}

fn date_control<'a>(
    i18n: I18n,
    field: Input,
    control: TextInput<'a, Message>,
    enabled: bool,
) -> Element<'a, Message> {
    row![
        control,
        discussion::with_tooltip(
            button(icon_svg(Icon::Calendar, 16.0).style(icon_btn_svg_style))
                .padding(SETTINGS_CONTROL_PADDING)
                .style(rounded_action_btn_style)
                .on_press_maybe(enabled.then(|| message(Event::OpenDatePicker(field)))),
            i18n.__("选择日期和时间"),
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn date_picker<'a>(
    i18n: I18n,
    title: &str,
    picker: &DateTimePicker,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let cancel = message(Event::DatePicker(PickerEvent::Cancel));
    let header = settings_modal_header(
        row![heading(title, 16), muted(i18n.__("本地时间"))]
            .spacing(8)
            .align_y(Alignment::Center)
            .wrap(),
        settings_close_button(cancel.clone()),
    );
    let calendar = calendar_month(
        i18n,
        picker.month,
        CalendarSelection { today: Local::now().date_naive(), start: Some(picker.date), end: None },
        |offset| message(Event::DatePicker(PickerEvent::Navigate(offset))),
        |date| message(Event::DatePicker(PickerEvent::Date(date))),
    );
    let time = time_controls(i18n, picker.time, false, |time| {
        message(Event::DatePicker(PickerEvent::Time(time)))
    });
    let selected = picker.date.and_time(picker.time).format("%Y-%m-%d %H:%M").to_string();
    let actions = row![
        muted(selected).width(Length::Fill).wrapping(text::Wrapping::WordOrGlyph),
        button(text(i18n.__("取消")).size(13))
            .padding(SETTINGS_CONTROL_PADDING)
            .style(rounded_action_btn_style)
            .on_press(cancel.clone()),
        button(text(i18n.__("确认")).size(13))
            .padding(SETTINGS_CONTROL_PADDING)
            .style(primary_action_btn_style)
            .on_press(message(Event::DatePicker(PickerEvent::Confirm))),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let footer = column![time, actions].spacing(10);
    let card = settings_modal_layout(header, calendar, Some(footer.into()))
        .width(380)
        .height(444)
        .style(opaque_card_style);
    settings_modal_overlay_with_escape_and_backdrop_dismiss(base, cancel, card)
}

fn remaining_adjustment<'a>(
    i18n: I18n,
    draft: &'a LogDraft,
    remaining: Option<u64>,
    enabled: bool,
) -> Column<'a, Message> {
    let options = row([
        (RemainingMode::Auto, "自动调整"),
        (RemainingMode::Keep, "保持不变"),
        (RemainingMode::Set, "设为"),
        (RemainingMode::Reduce, "缩减"),
    ]
    .map(|(mode, label)| {
        settings_tab_button(
            i18n.__(label),
            draft.remaining_mode == mode,
            enabled.then(|| message(Event::RemainingMode(mode))),
        )
        .into()
    }))
    .spacing(4)
    .wrap();
    let current = remaining
        .map(|seconds| duration_label(i18n, seconds))
        .unwrap_or_else(|| i18n.__("未设置").into());
    let current = i18n.format("当前剩余时间：%s", &[current.as_str().into()]).unwrap_or(current);
    let mut adjustment =
        column![muted(current).wrapping(text::Wrapping::WordOrGlyph), options].spacing(6);
    if matches!(draft.remaining_mode, RemainingMode::Set | RemainingMode::Reduce) {
        adjustment = adjustment.push(input(Input::Remaining, "1h 30m", &draft.remaining, enabled));
    }
    adjustment.width(Length::Fill)
}

fn work_log_help(i18n: I18n) -> Element<'static, Message> {
    let description = [
        i18n.__("纯数字按小时计算，例如 8 表示 8 小时，8.5 表示 8 小时 30 分钟。最多支持 3 位小数，换算后舍去不足 1 秒的部分。"),
        i18n.__("可用 w、d、h、m、s 分别表示周、天、小时、分钟和秒，例如 1h 30m。1 周按 5 个工作日计算，1 天按 8 小时计算。"),
        "",
        i18n.__("填写本次实际投入的工时，按本地时间选择工作开始日期和时间。可在工作描述中简要记录完成的内容。"),
        "",
        i18n.__("预估时间是预计完成任务所需的总时长。剩余时间是从现在起预计还需要的时长。"),
        i18n.__("自动调整会从剩余预估中扣除本次工时，最低为 0。编辑日志时按工时差额调整。"),
        i18n.__("保持不变会沿用当前剩余预估。未设置时会保持未设置。"),
        i18n.__("设为可直接指定新的剩余时间。"),
        i18n.__("缩减会按指定时长扣减剩余预估，最低为 0。未设置剩余预估时按 0 计算。"),
    ]
    .join("\n");
    let body = selectable_titled_text(i18n.__("工作日志与时间追踪"), description, None, i18n);
    let scroll = scrollable(container(body).padding([0, 7]))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(4).scroller_width(4),
        ))
        .height(Length::Shrink);
    settings_interactive_hover_help(container(scroll).max_height(440).into())
}

fn opaque_card_style(theme: &Theme) -> container::Style {
    let mut style = settings_modal_card_style(theme);
    if let Some(Background::Color(color)) = &mut style.background {
        color.a = 1.0;
    }
    style
}

fn edit_icon() -> Svg<'static> {
    icon_svg(Icon::Pencil, 12.0).style(muted_icon)
}

fn action<'a>(
    glyph: Svg<'a>,
    label: &'static str,
    enabled: bool,
    action: Event,
) -> Element<'a, Message> {
    discussion::with_tooltip(
        button(container(glyph).center(Length::Fill))
            .width(ACTION_SIZE)
            .height(ACTION_SIZE)
            .padding(6)
            .style(quiet_action)
            .on_press_maybe(enabled.then(|| message(action))),
        label,
    )
}

fn input<'a>(
    field: Input,
    placeholder: &str,
    value: &str,
    enabled: bool,
) -> TextInput<'a, Message> {
    let mut input = settings_text_input(placeholder, value).width(Length::Fill);
    if enabled {
        input = input.on_input(move |value| message(Event::Input(field, value)));
    }
    input
}

fn duration_hint(i18n: I18n) -> &'static str {
    i18n.__("纯数字按小时计算，例如 8.5。最多支持 3 位小数。")
}

fn duration_label(i18n: I18n, seconds: u64) -> String {
    if (1..60).contains(&seconds) {
        return i18n
            .format("%u秒", &[(seconds as u32).into()])
            .unwrap_or_else(|_| duration(seconds));
    }
    duration(seconds)
}

fn message(action: Event) -> Message {
    event(DetailEvent::TimeTracking(action))
}
