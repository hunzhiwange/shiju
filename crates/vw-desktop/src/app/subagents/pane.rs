use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::{
    rounded_action_btn_style, settings_muted_text_style,
};
use desktop_workspace::views::project::layout::subagents as shared;
use iced::widget::{button, column, container, text};
use iced::{Alignment, Element, Length};

use super::{Detail, Event, action_message, composer, entry, history, message, roster};
use crate::app::{App, Message};

pub(crate) fn overview(app: &App) -> Element<'static, Message> {
    let entries = (app.subagents.is_current(app) && app.subagents.roster.value.is_some())
        .then(|| roster(app));
    shared::summary(
        I18n::new(app.general_settings.desktop_locale),
        entries.as_deref(),
        message(Event::OpenRoster),
    )
}

pub(crate) fn view(app: &App, separate_pane: bool) -> Element<'_, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let body = if app.session_state.active_session_id.is_none() {
        notice(i18n.__("暂无活动会话"), None, i18n)
    } else if !app.subagents.is_current(app) {
        notice(i18n.__("加载中…"), None, i18n)
    } else if let Some(detail) = &app.subagents.selected {
        let transcript = transcript_view(app, detail, i18n);
        let conversation = if let Some(state) = app.subagents.composers.get(&detail.id) {
            column![transcript, composer::view(i18n, detail, state, detail.summary.value.as_ref()),]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            transcript
        };
        shared::detail(
            i18n,
            entry(app, &detail.id),
            detail.history.value.as_deref().and_then(super::Transcript::model),
            conversation,
            action_message,
        )
    } else if app.subagents.roster.value.is_some() {
        let now = crate::app::time::now_ms();
        shared::roster(
            i18n,
            roster(app),
            |finished| {
                crate::app::components::chat_panel::utils::relative_time_bucket(finished, now)
            },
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
    column![shared::panel_header(i18n, refresh, message(Event::Close)), body]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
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
    let transcript = match detail.history.value.as_deref() {
        Some(transcript) if !transcript.is_empty() => transcript,
        _ if detail.history.pending.is_some() => return notice(i18n.__("加载中…"), None, i18n),
        _ if detail.history.failed => {
            return notice(i18n.__("无法读取子会话"), Some(Event::Refresh), i18n);
        }
        _ => return notice(i18n.__("子会话暂无消息"), None, i18n),
    };

    let view = history::view(app, detail, transcript, i18n);
    if !detail.history.failed {
        return view;
    }
    let warning = text(i18n.__("无法读取子会话")).size(12).style(settings_muted_text_style);
    column![container(warning).padding([6, 18]), view].height(Length::Fill).into()
}
