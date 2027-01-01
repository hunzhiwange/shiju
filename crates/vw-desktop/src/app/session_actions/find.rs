use std::borrow::Cow;
use std::ops::Range;

use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, rounded_action_btn_style,
    settings_close_button, settings_muted_text_style, settings_text_input_style,
};
use iced::widget::{Id, button, column, container, operation, row, text, text_input};
use iced::{Alignment, Element, Length, Task, Theme};

use super::{Action, App, Find, Message, send};
use crate::app::message::{ChatMessage, ProjectMessage};
use crate::app::models;
use crate::app::state::ChatPanelMode;

fn input_id() -> Id {
    Id::new("current_session_find")
}

fn visible(message: &models::ChatMessage) -> Option<Cow<'_, str>> {
    match message.role {
        models::ChatRole::User => Some(Cow::Borrowed(&message.content)),
        models::ChatRole::Assistant => {
            Some(Cow::Owned(crate::app::ui::chat::split_think(&message.content).1))
        }
        _ => None,
    }
}

fn matches(messages: &[models::ChatMessage], query: &str) -> Vec<(usize, Range<usize>)> {
    let mut hits = Vec::new();
    if query.is_empty() {
        return hits;
    }
    let Ok(pattern) =
        regex::RegexBuilder::new(&regex::escape(query)).case_insensitive(true).build()
    else {
        return hits;
    };
    for (index, message) in messages.iter().enumerate() {
        if let Some(content) = visible(message) {
            hits.extend(pattern.find_iter(&content).map(|hit| (index, hit.range())));
        }
    }
    hits
}

fn active(app: &App) -> Option<&Find> {
    app.navigation_sidebar.session_find.as_ref().filter(|find| {
        app.session_state.active_session_id.as_ref() == Some(&find.session_id)
            && app.chat_view.chat_panel_mode == ChatPanelMode::Conversation
    })
}

pub(crate) fn highlighted(app: &App) -> Option<usize> {
    let find = active(app)?;
    find.hits.get(find.selected).map(|hit| hit.0)
}

fn locate(app: &mut App) -> Task<Message> {
    highlighted(app).map_or_else(Task::none, |index| {
        crate::app::message::chat::update(app, ChatMessage::LocateChatMessageIndex(index))
    })
}

pub(crate) fn refreshed(app: &mut App) -> Task<Message> {
    let Some(state) = active(app) else { return Task::none() };
    if state.query.is_empty() {
        return operation::focus(input_id());
    }
    let query = state.query.clone();
    let selected = state.selected;
    if let Some(state) = app.navigation_sidebar.session_find.as_mut() {
        state.hits = matches(&app.chat_view.chat, &query);
        state.selected = selected.min(state.hits.len().saturating_sub(1));
        state.earlier = false;
    }
    locate(app)
}

pub(super) fn open(app: &mut App, id: String) -> Task<Message> {
    let open = if app.session_state.active_session_id.as_ref() != Some(&id) {
        let Some(path) = app.known_session_directory(&id) else { return Task::none() };
        crate::app::message::project::update(
            app,
            ProjectMessage::OpenProjectSessionPressed(path, id.clone()),
        )
    } else {
        Task::none()
    };
    app.chat_view.chat_panel_mode = ChatPanelMode::Conversation;
    if active(app).is_none_or(|state| state.session_id != id) {
        app.navigation_sidebar.session_find = Some(Find { session_id: id, ..Default::default() });
    }
    Task::batch([open, operation::focus(input_id())])
}

pub(crate) fn shortcut(app: &mut App) -> Option<Task<Message>> {
    if app.navigation_tabs.screen != crate::app::Screen::Project
        || app.navigation_panels.show_system_settings
        || app.navigation_panels.show_settings
        || app.search.show_search_overlay
        || app.navigation_sidebar.snooze_modal.is_some()
        || app.navigation_sidebar.custom_section_modal.is_some()
        || app.navigation_sidebar.create_project_modal.is_some()
        || (!app.is_chat_fullscreen() && app.focus_area != crate::app::FocusArea::None)
        || (crate::app::resource_tabs::active_promoted(app).is_some()
            && app.main_tabs.active_chat.is_none())
    {
        return None;
    }
    let id = app.session_state.active_session_id.clone()?;
    Some(open(app, id))
}

pub(crate) fn history_task(app: &mut App) -> Option<Task<Message>> {
    let session_id = app.session_state.active_session_id.clone()?;
    let directory = app
        .known_session_directory(&session_id)
        .filter(|path| !path.trim().is_empty())
        .or_else(|| app.navigation_tabs.project_path.clone())?;
    let timeline = app.session_state.paged_chat_timeline.as_mut()?;
    let cursor = timeline.before_cursor()?.to_owned();
    if !timeline.begin_prepend(&cursor) {
        return None;
    }
    Some(crate::app::message::project::helpers::load_session_history_page_task(
        directory,
        session_id,
        timeline.generation(),
        cursor,
    ))
}

fn earlier(app: &mut App) -> Task<Message> {
    let Some(timeline) = app.session_state.paged_chat_timeline.as_ref() else {
        return Task::none();
    };
    let Some(state) = app.navigation_sidebar.session_find.as_mut() else { return Task::none() };
    state.earlier = timeline.before_cursor().is_some();
    state.failed = false;
    if !state.earlier || timeline.in_flight_before().is_some() {
        return Task::none();
    }
    if let Some(task) = history_task(app) {
        return task;
    }
    failed_page(app);
    Task::none()
}

pub(crate) fn failed_page(app: &mut App) {
    if let Some(state) = app.navigation_sidebar.session_find.as_mut()
        && state.earlier
    {
        state.earlier = false;
        state.failed = true;
    }
}

pub(crate) fn prepended(app: &mut App, inserted: usize) -> Task<Message> {
    if active(app).is_none() {
        return Task::none();
    }
    let Some(state) = app.navigation_sidebar.session_find.as_mut() else { return Task::none() };
    let mut new =
        matches(&app.chat_view.chat[..inserted.min(app.chat_view.chat.len())], &state.query);
    let count = new.len();
    for hit in &mut state.hits {
        hit.0 += inserted;
    }
    new.append(&mut state.hits);
    state.hits = new;
    if !state.earlier {
        if state.hits.len() > count {
            state.selected += count;
        }
        return Task::none();
    }
    if count == 0 && inserted > 0 {
        return earlier(app);
    }
    state.earlier = false;
    state.selected = count.saturating_sub(1);
    locate(app)
}

pub(super) fn query(app: &mut App, value: String) -> Task<Message> {
    if active(app).is_none() {
        return Task::none();
    }
    let Some(state) = app.navigation_sidebar.session_find.as_mut() else { return Task::none() };
    state.hits = matches(&app.chat_view.chat, &value);
    state.query = value;
    state.selected = 0;
    state.earlier = false;
    state.failed = false;
    locate(app)
}

pub(super) fn step(app: &mut App, forward: bool) -> Task<Message> {
    if active(app).is_none() {
        return Task::none();
    }
    let Some(state) = app.navigation_sidebar.session_find.as_mut() else { return Task::none() };
    if state.earlier || state.query.is_empty() {
        return Task::none();
    }
    let n = state.hits.len();
    if n == 0 {
        return earlier(app);
    }
    state.selected = if forward { (state.selected + 1) % n } else { (state.selected + n - 1) % n };
    locate(app)
}

pub(super) fn older(app: &mut App) -> Task<Message> {
    if active(app).is_some_and(|state| !state.query.is_empty()) {
        return earlier(app);
    }
    Task::none()
}

pub(crate) fn bar(app: &App) -> Option<Element<'_, Message>> {
    let state = active(app)?;
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let field = text_input(i18n.__("会话内查找"), &state.query)
        .id(input_id())
        .on_input(|value| send(Action::Query(value)))
        .on_submit(send(Action::Next(true)))
        .padding(SETTINGS_CONTROL_PADDING)
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .style(settings_text_input_style)
        .width(Length::Fill);
    let total = state.hits.len();
    let position = if total == 0 { 0 } else { state.selected + 1 };
    let mut line = row![
        field,
        text(format!("{position} / {total}")).size(12).style(settings_muted_text_style)
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    for (label, forward) in [("↑", false), ("↓", true)] {
        line = line.push(
            button(text(label).size(14))
                .padding([5, 9])
                .style(rounded_action_btn_style)
                .on_press_maybe((total > 0 && !state.earlier).then(|| send(Action::Next(forward)))),
        );
    }
    line = line.push(settings_close_button(send(Action::CloseFind)));
    let mut body = column![line].spacing(5);
    if let Some((index, range)) = state.hits.get(state.selected)
        && let Some(content) = app.chat_view.chat.get(*index).and_then(visible)
        && let Some(hit) = content.get(range.clone())
    {
        let prefix = &content[..range.start];
        let start = prefix.char_indices().rev().nth(23).map_or(0, |p| p.0);
        let suffix: String = content[range.end..].chars().take(32).collect();
        let clean = |s: &str| s.replace(['\r', '\n'], " ");
        let snippet = hit.chars().take(36).collect::<String>();
        let mark = container(text(clean(&snippet)).size(13)).style(|theme: &Theme| {
            let pair = theme.extended_palette().primary.strong;
            container::Style {
                background: Some(pair.color.into()),
                text_color: Some(pair.text),
                ..Default::default()
            }
        });
        body = body.push(
            row![text(clean(&prefix[start..])).size(13), mark, text(clean(&suffix)).size(13)]
                .clip(true),
        );
    }
    if !state.query.is_empty()
        && app
            .session_state
            .paged_chat_timeline
            .as_ref()
            .is_some_and(|t| t.before_cursor().is_some())
    {
        let label = if state.failed {
            i18n.__("读取失败，重试")
        } else if state.earlier {
            i18n.__("正在查找更早的消息…")
        } else {
            i18n.__("仅统计已加载消息，继续向前查找")
        };
        body = body.push(
            button(text(label).size(12))
                .style(rounded_action_btn_style)
                .padding([4, 8])
                .on_press_maybe((!state.earlier).then(|| send(Action::Earlier))),
        );
    }
    Some(container(body).padding([5, 10]).width(Length::Fill).into())
}

#[cfg(test)]
#[path = "find_tests.rs"]
mod tests;
