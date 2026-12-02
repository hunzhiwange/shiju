use super::{
    discussion, display_author, event, field, heading, icon, muted, property_text, quiet_action,
};
use crate::app::i18n::I18n;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::detail::time_tracking::{
    Draft, Editor, Event, FIRST_INPUT_ID, Input, LogDraft, RemainingMode, duration, time_input,
};
use desktop_task_board::detail::{Event as DetailEvent, State};
use desktop_task_model::Task;
use desktop_ui_controls::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style, settings_close_button,
    settings_error_banner, settings_field_label, settings_modal_header, settings_modal_layout,
    settings_modal_overlay_with_escape, settings_tab_button, settings_text_editor,
    settings_text_input,
};
use iced::widget::{Column, Space, TextInput, button, column, container, progress_bar, row, text};
use iced::{Alignment, Element, Length, Theme};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskTimeTracking as Tracking, AgentSchedulerTaskWorkLog as WorkLog,
};

pub(super) fn section<'a>(i18n: I18n, state: &State, editable: bool) -> Column<'a, Message> {
    let available = editable && state.data.is_some();
    let header = row![
        heading(i18n.__("时间追踪"), 14).width(Length::Fill),
        action(Icon::Pencil, i18n.__("编辑时间追踪"), available, Event::EditTracking),
        action(Icon::Plus, i18n.__("记录工时"), available, Event::AddLog),
    ]
    .spacing(3)
    .align_y(Alignment::Center);
    let content = column![header].spacing(7).width(Length::Fill);
    let Some(detail) = &state.data else { return content };
    let tracking = &detail.collaboration.time_tracking;
    let start = time_input(tracking.started_at_ms);
    let end = time_input(tracking.ended_at_ms);
    let display_time = |value: String| if value.is_empty() { "—".into() } else { value };
    let spent = tracking.spent_minutes();
    let estimate = tracking.estimate_minutes.map(u64::from);
    let remaining = tracking.remaining_minutes().map(u64::from);
    let scale = spent
        .saturating_add(remaining.unwrap_or_default())
        .max(estimate.unwrap_or_default())
        .max(1);

    content
        .push(field(i18n.__("开始时间"), property_text(display_time(start))))
        .push(field(i18n.__("结束时间"), property_text(display_time(end))))
        .push(meter(i18n, "预估时间", estimate, scale, progress_bar::primary))
        .push(meter(i18n, "剩余时间", remaining, scale, progress_bar::warning))
        .push(meter(i18n, "已登记工时", Some(spent), scale, progress_bar::success))
}

fn meter<'a>(
    i18n: I18n,
    label: &'static str,
    minutes: Option<u64>,
    scale: u64,
    style: fn(&Theme) -> progress_bar::Style,
) -> Element<'a, Message> {
    let value = minutes.map(duration).unwrap_or_else(|| "—".into());
    let amount = minutes.unwrap_or_default() as f32;
    container(
        column![
            row![muted(i18n.__(label)).width(Length::Fill), text(value).size(12),]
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

pub(super) fn entry<'a>(i18n: I18n, log: &'a WorkLog, editable: bool) -> Element<'a, Message> {
    let author = display_author(i18n, &log.author);
    let date = time_input(Some(log.created_at_ms));
    let mut metadata = row![heading(author, 13), muted(i18n.__("添加了工作日志")), muted(date),]
        .spacing(7)
        .align_y(Alignment::Center)
        .extend(log.edited_at_ms.map(|_| muted(i18n.__("已编辑")).into()))
        .width(Length::Fill);
    if log.can_manage && editable {
        metadata = metadata.push(action(
            Icon::Pencil,
            i18n.__("编辑工作日志"),
            true,
            Event::EditLog(log.id.clone()),
        ));
    }
    let mut work = column![
        row![
            heading(duration(u64::from(log.spent_minutes)), 15),
            muted(i18n.__("工作开始时间")),
            muted(time_input(Some(log.started_at_ms))),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .wrap()
    ]
    .spacing(6);
    if !log.description.is_empty() {
        work = work.push(
            text(&log.description).size(13).line_height(1.45).wrapping(text::Wrapping::WordOrGlyph),
        );
    }
    container(
        column![
            row![discussion::avatar_with_size(author, 24), metadata.wrap()]
                .spacing(8)
                .align_y(Alignment::Center),
            container(work).padding(iced::Padding::ZERO.left(32)),
        ]
        .spacing(7),
    )
    .padding([10, 12])
    .width(Length::Fill)
    .style(super::surface)
    .into()
}

pub(super) fn modal<'a>(
    app: &'a App,
    i18n: I18n,
    task: &Task,
    editor: &'a Editor,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let pending = state.write_pending();
    let enabled = !pending && !task.archived && !task.deleted;
    let close = message(Event::Close);
    let (title, submit, height, body) = match &editor.draft {
        Draft::Tracking(draft) => (
            "编辑时间追踪",
            "保存",
            450.0,
            column![
                labeled(
                    i18n,
                    "开始时间",
                    input(Input::Start, "YYYY-MM-DD HH:mm", &draft.start, enabled)
                        .id(FIRST_INPUT_ID)
                ),
                labeled(
                    i18n,
                    "结束时间",
                    input(Input::End, "YYYY-MM-DD HH:mm", &draft.end, enabled)
                ),
                labeled(
                    i18n,
                    "预估时间",
                    input(Input::Estimate, "1h 30m", &draft.estimate, enabled)
                ),
                labeled(
                    i18n,
                    "剩余时间",
                    input(
                        Input::Remaining,
                        i18n.__("留空时按预估和已登记工时计算"),
                        &draft.remaining,
                        enabled
                    )
                ),
                duration_hint(i18n),
            ]
            .spacing(12),
        ),
        Draft::Log(draft) => (
            if draft.is_edit() { "编辑工作日志" } else { "记录工时" },
            if draft.is_edit() { "保存" } else { "记录" },
            540.0,
            work_log_form(
                i18n,
                draft,
                state.data.as_ref().map(|data| &data.collaboration.time_tracking),
                enabled,
            ),
        ),
    };
    let body = body.extend(editor.error.map(|error| settings_error_banner(i18n.__(error))));
    let header =
        settings_modal_header(heading(i18n.__(title), 18), settings_close_button(close.clone()));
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
        .max_width(508)
        .height(height);
    settings_modal_overlay_with_escape(base, close, card)
}

fn work_log_form<'a>(
    i18n: I18n,
    draft: &'a LogDraft,
    tracking: Option<&Tracking>,
    enabled: bool,
) -> Column<'a, Message> {
    let remaining = tracking.and_then(Tracking::remaining_minutes);
    let options = row([
        (RemainingMode::Auto, "自动调整"),
        (RemainingMode::Keep, "保持不变"),
        (RemainingMode::Set, "设为"),
        (RemainingMode::Reduce, "缩减"),
    ]
    .map(|(mode, label)| {
        let available = enabled && (mode != RemainingMode::Reduce || remaining.is_some());
        settings_tab_button(
            i18n.__(label),
            draft.remaining_mode == mode,
            available.then(|| message(Event::RemainingMode(mode))),
        )
        .into()
    }))
    .spacing(4)
    .wrap();
    let mut adjustment = column![
        row![
            settings_field_label(i18n.__("剩余时间")),
            muted(remaining.map(|m| duration(u64::from(m))).unwrap_or_else(|| "—".into())),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        options
    ]
    .spacing(6);
    if matches!(draft.remaining_mode, RemainingMode::Set | RemainingMode::Reduce) {
        adjustment = adjustment.push(input(Input::Remaining, "1h 30m", &draft.remaining, enabled));
    }
    let mut description = settings_text_editor(&draft.description).height(112);
    if enabled {
        description = description.on_action(|action| message(Event::Description(action)));
    }
    column![
        labeled(
            i18n,
            "工时",
            input(Input::Spent, "1h 30m", &draft.spent, enabled).id(FIRST_INPUT_ID)
        ),
        duration_hint(i18n),
        labeled(
            i18n,
            "工作开始时间",
            input(Input::Start, "YYYY-MM-DD HH:mm", &draft.start, enabled)
        ),
        adjustment,
        labeled(i18n, "工作描述", description),
    ]
    .spacing(12)
    .width(Length::Fill)
}

fn action<'a>(
    glyph: Icon,
    label: &'static str,
    enabled: bool,
    action: Event,
) -> Element<'a, Message> {
    discussion::with_tooltip(
        button(icon(glyph))
            .padding(6)
            .style(quiet_action)
            .on_press_maybe(enabled.then(|| message(action))),
        label,
    )
}

fn labeled<'a>(
    i18n: I18n,
    label: &'static str,
    input: impl Into<Element<'a, Message>>,
) -> Column<'a, Message> {
    column![settings_field_label(i18n.__(label)), input.into()].spacing(5).width(Length::Fill)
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

fn duration_hint<'a>(i18n: I18n) -> Element<'a, Message> {
    muted(i18n.__("例如 1h 30m。1d 为 8 小时，1w 为 5 个工作日。"))
        .wrapping(text::Wrapping::WordOrGlyph)
        .into()
}

fn message(action: Event) -> Message {
    event(DetailEvent::TimeTracking(action))
}
