use super::{
    TextRow, discussion, display_author, event, heading, muted, property_rows as ui, quiet_action,
};
use crate::app::components::system_settings_common::{
    icon_btn, primary_action_btn_style, settings_close_button, settings_divider,
    settings_text_input,
};
use crate::app::i18n::I18n;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::detail::{Event, Field, PROPERTY_INPUT_ID};
use desktop_task_model::Task;
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length, Theme};
use std::collections::BTreeSet;

pub(super) fn property<'a>(
    app: &App,
    task: &Task,
    i18n: I18n,
    selected: &TextRow,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let subscribers = board.task_followers(task);
    let enabled = can_edit(app, task);
    let open = board.detail.editor == Some(Field::Followers) && board.detail.toolbar.is_none();
    let highlighted = open || board.work_task_subscribed(task);
    let badge = button(selected.text(subscribers.len().to_string(), 12.0, Length::Shrink))
        .padding([4, 8])
        .style(move |theme: &Theme, status| {
            let palette = theme.extended_palette();
            let colors = match (highlighted, status) {
                (_, button::Status::Disabled) => palette.background.weak,
                (true, button::Status::Hovered | button::Status::Pressed) => palette.primary.base,
                (true, _) => palette.primary.weak,
                (false, button::Status::Hovered | button::Status::Pressed) => {
                    palette.background.strong
                }
                (false, _) => palette.background.weak,
            };
            button::Style {
                background: Some(colors.color.into()),
                text_color: colors.text,
                border: iced::border::rounded(999),
                ..Default::default()
            }
        })
        .on_press_maybe(
            (enabled || open).then(|| event(Event::EditField((!open).then_some(Field::Followers)))),
        );

    let badge = if open {
        ui::popup(badge.into(), picker(app, task, i18n, subscribers, enabled), 288.0)
    } else {
        discussion::with_tooltip(badge, i18n.__("订阅人"))
    };
    container(row![badge].extend(toggle(app, task, i18n)).spacing(4).align_y(Alignment::Center))
        .padding([1, 7])
        .into()
}

pub(super) fn toggle<'a>(app: &App, task: &Task, i18n: I18n) -> Option<Element<'a, Message>> {
    let viewer = app.task_board.work_viewer_id.as_deref()?;
    let subscribed = app.task_board.work_task_subscribed(task);
    let label = if subscribed { "停止订阅" } else { "开始订阅" };
    Some(
        button(text(i18n.__(label)).size(13).wrapping(text::Wrapping::WordOrGlyph))
            .padding([5, 6])
            .style(|theme, status| {
                let mut style = quiet_action(theme, status);
                if status != button::Status::Disabled {
                    style.text_color = theme.palette().primary;
                }
                style
            })
            .on_press_maybe(can_edit(app, task).then(|| set_subscription(viewer, !subscribed)))
            .into(),
    )
}

fn can_edit(app: &App, task: &Task) -> bool {
    !task.deleted && app.task_board.detail.data.is_some() && !app.task_board.detail.write_pending()
}

fn set_subscription(id: &str, following: bool) -> Message {
    event(Event::SetFollower { member_id: id.to_owned(), following })
}

fn picker<'a>(
    app: &App,
    task: &Task,
    i18n: I18n,
    subscribers: &[String],
    enabled: bool,
) -> Element<'a, Message> {
    let header = row![
        heading(i18n.__("订阅人"), 14).width(Length::Fill),
        settings_close_button(event(Event::EditField(None))),
    ]
    .align_y(Alignment::Center);
    let members = if subscribers.is_empty() {
        container(muted(i18n.__("暂无订阅人")).size(13)).padding([4, 0]).into()
    } else {
        let items = column(subscribers.iter().map(|id| {
            let name = display_author(i18n, id);
            row![
                container(ui::value(discussion::avatar_with_size(name, 20), name, false))
                    .width(Length::Fill),
                icon_btn(
                    Icon::X,
                    i18n.__("移除订阅人"),
                    enabled.then(|| set_subscription(id, false))
                ),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
        }))
        .spacing(2);
        ui::options(items, 100.0)
    };

    let draft = &app.task_board.detail.input;
    let query = draft.trim();
    let candidates = candidate_ids(app, task)
        .chain(subscribers.iter().map(String::as_str))
        .filter(|id| !id.is_empty())
        .collect::<BTreeSet<_>>();
    let id = candidates
        .get(query)
        .copied()
        .or_else(|| candidates.iter().copied().find(|id| display_author(i18n, id) == query))
        .unwrap_or(query);
    let add = (enabled && !id.is_empty() && !subscribers.iter().any(|member| member == id))
        .then(|| set_subscription(id, true));
    let input =
        settings_text_input(i18n.__("输入用户名"), draft).id(PROPERTY_INPUT_ID).width(Length::Fill);
    let mut input =
        if enabled { input.on_input(|value| event(Event::FieldInput(value))) } else { input };
    if let Some(message) = add.clone() {
        input = input.on_submit(message);
    }
    let entry = row![
        input,
        button(text(i18n.__("添加")).size(13))
            .padding([7, 10])
            .style(primary_action_btn_style)
            .on_press_maybe(add),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let search = query.to_lowercase();
    let mut matches = candidates
        .into_iter()
        .filter(|id| {
            !subscribers.iter().any(|member| member == id)
                && (id.to_lowercase().contains(&search)
                    || display_author(i18n, id).to_lowercase().contains(&search))
        })
        .peekable();
    let mut body =
        column![header, members, settings_divider(), muted(i18n.__("添加订阅人")), entry]
            .spacing(6);
    if matches.peek().is_some() {
        let choices = column(matches.map(|id| {
            let name = display_author(i18n, id);
            ui::choice(
                ui::value(discussion::avatar_with_size(name, 20), name, false),
                false,
                enabled.then(|| set_subscription(id, true)),
            )
        }))
        .spacing(2);
        body = body.push(ui::options(choices, 104.0));
    }
    container(body).padding([4, 5]).into()
}

fn candidate_ids<'a>(app: &'a App, task: &'a Task) -> impl Iterator<Item = &'a str> {
    let board = &app.task_board;
    let tasks = || board.task_board_tasks.iter().chain(std::iter::once(task));
    board
        .work_viewer_id
        .as_deref()
        .into_iter()
        .chain(board.detail.data.as_ref().and_then(|detail| detail.created_by.as_deref()))
        .chain(tasks().filter_map(|task| task.created_by.as_deref()))
        .chain(tasks().filter_map(move |task| {
            let assignee = task.assignee.as_str();
            (task.assigned_team.is_none()
                && assignee != "VibeWindow"
                && !app
                    .agents_settings
                    .entries
                    .iter()
                    .any(|agent| assignee == agent.key || assignee == agent.label))
            .then_some(assignee)
        }))
        .chain(board.detail.data.iter().flat_map(|detail| {
            detail
                .collaboration
                .comments
                .iter()
                .filter(|comment| !comment.deleted)
                .map(|comment| comment.author.as_str())
        }))
}
