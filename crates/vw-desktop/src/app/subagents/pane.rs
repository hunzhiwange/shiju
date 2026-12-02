use desktop_i18n::I18n;
use desktop_ui_controls::selectable_text::markdown_selection::selectable_readonly_text;
use desktop_ui_controls::system_settings_common::{
    rounded_action_btn_style, settings_muted_text_style,
};
use desktop_workspace::views::project::layout::subagents as shared;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Font, Length};
use session_ui_types::ChatRole;

use super::{Detail, Event, TranscriptItem, action_message, entry, message, roster};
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
        shared::detail(i18n, entry(app, &detail.id), history(detail, i18n), action_message)
    } else if app.subagents.roster.value.is_some() {
        shared::roster(i18n, roster(app), action_message)
    } else if app.subagents.roster.failed && app.subagents.roster.pending.is_none() {
        notice(i18n.__("无法加载子智能体列表"), Some(Event::Refresh), i18n)
    } else {
        notice(i18n.__("加载中…"), None, i18n)
    };

    let refresh = button(text(i18n.__("刷新")).size(12))
        .padding([5, 8])
        .style(rounded_action_btn_style)
        .on_press_maybe(
            app.session_state.active_session_id.is_some().then(|| message(Event::Refresh)),
        );
    let mut header = row![].spacing(6).align_y(Alignment::Center);
    if separate_pane {
        header = header.push(text(i18n.__("子智能体列表")).size(14));
    }
    header = header.push(Space::new().width(Length::Fill)).push(refresh);
    if separate_pane {
        header = header.push(
            button(text(i18n.__("关闭")).size(12))
                .padding([5, 8])
                .style(rounded_action_btn_style)
                .on_press(message(Event::Close)),
        );
    }
    column![header, body].spacing(10).width(Length::Fill).height(Length::Fill).into()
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

fn history(detail: &Detail, i18n: I18n) -> Element<'_, Message> {
    let rows = match &detail.history.value {
        Some(rows) if !rows.is_empty() => rows,
        _ if detail.history.pending.is_some() => return notice(i18n.__("加载中…"), None, i18n),
        _ if detail.history.failed => {
            return notice(i18n.__("无法读取子会话"), Some(Event::Refresh), i18n);
        }
        _ => return notice(i18n.__("子会话暂无消息"), None, i18n),
    };

    let mut content = column![].spacing(12).width(Length::Fill);
    if detail.history.failed {
        content =
            content.push(text(i18n.__("无法读取子会话")).size(12).style(settings_muted_text_style));
    }
    for item in rows.iter() {
        match item {
            TranscriptItem::Text { role, body } => {
                let label = if *role == ChatRole::User { "用户" } else { "助手" };
                content = content.push(
                    column![
                        text(i18n.__(label)).size(11).style(settings_muted_text_style),
                        selectable_readonly_text(
                            body.as_str(),
                            Length::Fill,
                            Font::DEFAULT,
                            &[],
                            i18n
                        ),
                    ]
                    .spacing(3),
                );
            }
            TranscriptItem::Tool { name, status } => {
                let visual = desktop_chat_tools::tool_presentation::tool_visual_state(status);
                content = content.push(
                    row![
                        text(name.as_str())
                            .size(12)
                            .width(Length::Fill)
                            .wrapping(text::Wrapping::WordOrGlyph),
                        text(i18n.__(visual.label))
                            .size(11)
                            .style(move |theme| text::Style { color: Some(visual.color(theme)) }),
                    ]
                    .spacing(7),
                );
            }
        }
    }
    scrollable(content)
        .id(detail.scroll.clone())
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4).spacing(7)))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
