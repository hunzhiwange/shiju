use desktop_i18n::I18n;
use desktop_ui_controls::status_animation::activity_spinner;
use desktop_ui_controls::system_settings_common::{
    rounded_action_btn_style, settings_muted_text_style,
};
use desktop_workspace::views::project::layout::{chat::conversation_layout, subagents as shared};
use iced::widget::{button, column, container, row, svg, text};
use iced::{Alignment, Element, Length, Theme};

use super::{Detail, Event, action_message, composer, entry, history, message, roster};
use crate::app::components::input_panel::agent_sessions::cached_running_agent_sessions;
use crate::app::{App, Message};

pub(crate) fn summary(app: &App) -> Option<Element<'static, Message>> {
    if !super::should_poll(app) || !super::has_subagents(app) {
        return None;
    }
    let entries = roster(app);
    Some(shared::summary(
        I18n::new(app.general_settings.desktop_locale),
        Some(&entries),
        app.status_animation_frame,
        message(Event::OpenRoster),
    ))
}

pub(crate) fn view(app: &App, separate_pane: bool) -> Element<'_, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let body = if app.session_state.active_session_id.is_none() {
        notice(i18n.__("暂无活动会话"), None, i18n)
    } else if !app.subagents.is_current(app) {
        notice(i18n.__("加载中…"), None, i18n)
    } else if let Some(detail) = &app.subagents.selected {
        let entry = entry(app, &detail.id);
        let stop = (!super::collaboration::controlled(app, &detail.id))
            .then(|| stop_plan_run(app, &entry)).flatten();
        conversation(app, detail, entry, None, stop, action_message)
    } else if app.subagents.roster.value.is_some() {
        let now = crate::app::time::now_ms();
        shared::roster(
            i18n,
            roster(app),
            app.status_animation_frame,
            |finished| {
                crate::app::components::chat_panel::utils::relative_time_bucket(finished, now)
            },
            |entry| stop_plan_run(app, entry),
            action_message,
        )
    } else if app.subagents.roster.failed && app.subagents.roster.pending.is_none() {
        notice(i18n.__("无法加载子智能体列表"), Some(Event::Refresh), i18n)
    } else {
        notice(i18n.__("加载中…"), None, i18n)
    };

    if !separate_pane {
        return body;
    }
    let refresh = app.session_state.active_session_id.is_some().then(|| message(Event::Refresh));
    column![shared::panel_header(i18n, "子智能体列表", None, refresh, message(Event::Close)), body]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub(super) fn conversation<'a>(
    app: &'a App,
    detail: &'a Detail,
    entry: shared::Entry,
    model: Option<&str>,
    stop: Option<Message>,
    action: fn(shared::Action) -> Message,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let transcript = container(transcript_view(app, detail, i18n))
        .height(Length::Fill)
        .padding(iced::Padding { top: 12.0, ..iced::Padding::ZERO });
    let summary = detail.summary.value.as_ref();
    let composer = app.subagents.composers.get(&detail.id)
        .filter(|_| !super::collaboration::controlled(app, &detail.id))
        .filter(|_| !summary.is_some_and(|summary| summary.plan_run))
        .map(|state| composer::view(app, i18n, detail, state, summary));
    let transcript = if super::collaboration::controlled(app, &detail.id) {
        column![text(i18n.__("只读历史，不含隐藏推理")).size(12), transcript].into()
    } else {
        transcript.into()
    };
    let body = conversation_layout(transcript, composer, 0.0, 0.0, false);
    let model = detail.displayed_history().and_then(super::Transcript::model).or(model);
    shared::detail(i18n, entry, model, body, stop, action)
}

fn stop_plan_run(app: &App, entry: &shared::Entry) -> Option<Message> {
    use desktop_chat_input::input_panel::agent_sessions::stoppable_plan_run_task_id;

    if !(entry.status.is_active() || entry.status == shared::Status::Unknown)
        || !app.session_is_requesting(&entry.session_id)
    {
        return None;
    }
    let children = cached_running_agent_sessions(app);
    let child = children.iter().find(|child| child.session_id == entry.session_id)?;
    let task_id = stoppable_plan_run_task_id(child)?;
    Some(Message::Chat(Box::new(crate::app::message::ChatMessage::StopPlanRun(task_id.to_owned()))))
}

fn notice<'a>(label: &'a str, retry: Option<Event>, i18n: I18n) -> Element<'a, Message> {
    let mut content = column![text(label).size(13).style(settings_muted_text_style)]
        .spacing(8)
        .align_x(Alignment::Center);
    if let Some(retry) = retry {
        content = content.push(
            button(text(i18n.__("重试")).size(12))
                .padding([5, 8])
                .style(rounded_action_btn_style)
                .on_press(message(retry)),
        );
    }
    container(content).center_x(Length::Fill).center_y(Length::Fill).into()
}

fn transcript_view<'a>(app: &'a App, detail: &'a Detail, i18n: I18n) -> Element<'a, Message> {
    let run = super::execution::current_run(app).filter(|run| run.session_id == detail.id);
    let execution = run.is_some();
    let unavailable = i18n.__(if execution { "无法读取对话" } else { "无法读取子会话" });
    if super::collaboration::controlled(app, &detail.id)
        && (detail.history.failed || detail.summary.failed || !super::collaboration::may_open(app, &detail.id))
    {
        return notice(i18n.__("无权查看或会话记录不存在"), Some(Event::Refresh), i18n);
    }
    let transcript = match detail.displayed_history() {
        Some(transcript) if !transcript.is_empty() => transcript,
        _ if run.is_some_and(|run| run.is_active()) => {
            let spinner =
                activity_spinner(app.status_animation_frame, 15.0).style(|theme: &Theme, _| {
                    svg::Style { color: Some(theme.extended_palette().primary.strong.color) }
                });
            let waiting = row![
                spinner,
                text(i18n.__("等待执行日志…")).size(13).style(settings_muted_text_style),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            return container(waiting).center_x(Length::Fill).center_y(Length::Fill).into();
        }
        _ if detail.history.pending.is_some() => return notice(i18n.__("加载中…"), None, i18n),
        _ if detail.history.failed => {
            return notice(unavailable, Some(Event::Refresh), i18n);
        }
        _ => return notice(i18n.__(if execution { "暂无对话记录" } else { "子会话暂无消息" }), None, i18n),
    };

    let recovery = detail.live.turn.as_ref().and_then(|turn| {
        let recovery = turn.recovery.as_ref()?;
        (!turn.finished && recovery.phase == gateway_chat_stream::GatewayModelRecoveryPhase::Waiting)
            .then(|| desktop_chat_view::message_view::recovery::localized_model_recovery_text(i18n, recovery))
    });
    let view = history::view(app, detail, transcript, i18n);
    let view = if recovery.is_some() {
        let status = desktop_chat_view::panel::conversation_reading_column(
            desktop_chat_view::message_view::recovery::recovery_notice_view(recovery),
            desktop_chat_view::panel::CONVERSATION_GUTTER,
        );
        column![view, status].spacing(6).height(Length::Fill).into()
    } else {
        view
    };
    if !detail.history.failed {
        return view;
    }
    let warning = text(unavailable).size(12).style(settings_muted_text_style);
    column![container(warning).padding([6, 18]), view].height(Length::Fill).into()
}
