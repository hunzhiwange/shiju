use super::{discussion, event, heading, icon, muted, property_rows, quiet_action, toolbar_action};
use crate::app::components::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style, settings_close_button, settings_divider,
    settings_field_label, settings_modal_header, settings_modal_layout, settings_tab_button,
    settings_text_editor, settings_text_input,
};
use crate::app::i18n::I18n;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::board::{task_status_marker, task_title};
use desktop_task_board::detail::Event as DetailEvent;
use desktop_task_board::detail::issue_links::{Draft, Event, Kind};
use desktop_task_model::{Task, TaskWorkflow};
use desktop_ui_controls::system_settings_common::settings_modal_overlay_with_escape;
use iced::widget::{Space, Text, button, column, container, row, text};
use iced::{Alignment, Element, Length, Theme};
use vw_api_agent_scheduler::AgentSchedulerTaskIssueLink as IssueLink;

pub(super) fn view<'a>(
    app: &'a App,
    i18n: I18n,
    task: &Task,
    workflow: Option<&TaskWorkflow>,
) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let editable = !task.archived && !task.deleted;
    let idle = !state.write_pending();
    let mut header = row![heading(i18n.__("问题链接"), 15), settings_divider()]
        .align_y(Alignment::Center)
        .spacing(10);
    if editable && state.data.is_some() {
        header = header.push(
            toolbar_action(Icon::Plus, i18n.__("添加链接"))
                .on_press_maybe(idle.then(|| message(Event::Open))),
        );
    }
    let mut content = column![header].spacing(8).width(Length::Fill);
    if let Some(detail) = &state.data {
        let links = &detail.collaboration.issue_links;
        if links.is_empty() {
            content = content.push(muted(i18n.__("暂无链接")));
        }
        content = content
            .extend(links.iter().map(|link| link_row(app, i18n, link, workflow, idle, editable)));
    }
    content.into()
}

fn link_row<'a>(
    app: &App,
    i18n: I18n,
    link: &'a IssueLink,
    workflow: Option<&TaskWorkflow>,
    idle: bool,
    editable: bool,
) -> Element<'a, Message> {
    let (glyph, label, subtitle, open, status) = match link {
        IssueLink::Task { task_id } => {
            let target = app
                .task_board
                .task_board_tasks
                .iter()
                .find(|task| task.id == *task_id && !task.deleted);
            let status = target.map(|task| {
                if task.archived {
                    i18n.__("已归档").to_owned()
                } else {
                    property_rows::workflow_status_label(i18n, task.status, workflow)
                }
            });
            (
                Icon::Link45Deg,
                target.map_or_else(|| task_id.clone(), task_label),
                None,
                idle.then(|| event(DetailEvent::OpenRelated(task_id.clone()))),
                status,
            )
        }
        IssueLink::Web { url, title, .. } => (
            Icon::Globe,
            title.clone(),
            Some(url.as_str()),
            Some(message(Event::OpenWeb(url.clone()))),
            None,
        ),
    };
    let enabled = open.is_some();
    let mut label = column![wrapped(label, 13).style(move |theme: &Theme| text::Style {
        color: Some(if enabled { theme.palette().primary } else { theme.palette().text }),
    })]
    .spacing(3);
    if let Some(subtitle) = subtitle {
        label = label.push(muted(subtitle).wrapping(text::Wrapping::WordOrGlyph));
    }
    let link_button =
        button(row![icon(glyph), label.width(Length::Fill)].spacing(8).align_y(Alignment::Center))
            .width(Length::Fill)
            .padding([5, 7])
            .style(quiet_action)
            .on_press_maybe(open);
    let mut line = row![link_button].spacing(6).align_y(Alignment::Center);
    if let Some(status) = status {
        line = line
            .push(container(muted(status).wrapping(text::Wrapping::WordOrGlyph)).max_width(110));
    }
    if editable {
        line = line.push(discussion::with_tooltip(
            button(icon(Icon::X))
                .padding(6)
                .style(quiet_action)
                .on_press_maybe(idle.then(|| message(Event::Remove(link.clone())))),
            i18n.__("移除链接"),
        ));
    }
    let mut content = column![line].width(Length::Fill).spacing(1);
    if let IssueLink::Web { note, .. } = link
        && !note.is_empty()
    {
        content = content.push(container(wrapped(note, 13)).padding([0, 29]));
    }
    content.into()
}

pub(super) fn modal<'a>(
    app: &'a App,
    i18n: I18n,
    task: &Task,
    draft: &'a Draft,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let pending = app.task_board.detail.write_pending();
    let editable = !pending && !task.archived && !task.deleted;
    let close = message(Event::Close);
    let tabs = row([(Kind::Task, "任务池任务"), (Kind::Web, "网页链接")].into_iter().map(
        |(kind, label)| {
            settings_tab_button(
                i18n.__(label),
                draft.kind == kind,
                editable.then(|| message(Event::Switch(kind))),
            )
            .into()
        },
    ))
    .spacing(6);
    let mut header = column![
        settings_modal_header(
            heading(i18n.__("添加链接"), 18),
            settings_close_button(close.clone())
        ),
        tabs,
    ]
    .spacing(12);
    let body = match draft.kind {
        Kind::Task => {
            let mut search =
                settings_text_input(i18n.__("搜索任务…"), &draft.search).width(Length::Fill);
            if editable {
                search = search.on_input(|query| message(Event::Search(query)));
            }
            header = header.push(search);
            task_picker(app, i18n, task, draft, editable)
        }
        Kind::Web => web_form(i18n, draft, editable),
    };
    let footer = row![
        Space::new().width(Length::Fill),
        button(text(i18n.__("取消")).size(13))
            .padding([8, 14])
            .style(rounded_action_btn_style)
            .on_press_maybe((!pending).then(|| close.clone())),
        button(text(i18n.__(if pending { "保存中…" } else { "添加" })).size(13))
            .padding([8, 14])
            .style(primary_action_btn_style)
            .on_press_maybe((editable && draft.can_add()).then(|| message(Event::Add))),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let card = settings_modal_layout(header, body, Some(footer.into()))
        .width(Length::Fill)
        .max_width(510)
        .height(440);
    settings_modal_overlay_with_escape(base, close, card)
}

fn task_picker<'a>(
    app: &'a App,
    i18n: I18n,
    task: &Task,
    draft: &Draft,
    editable: bool,
) -> Element<'a, Message> {
    let links = app
        .task_board
        .detail
        .data
        .as_ref()
        .map(|detail| detail.collaboration.issue_links.as_slice())
        .unwrap_or_default();
    let query = draft.search.trim().to_lowercase();
    let mut choices = column![].spacing(5).width(Length::Fill);
    let mut has_matches = false;
    for candidate in &app.task_board.task_board_tasks {
        if candidate.id == task.id || candidate.deleted {
            continue;
        }
        let label = task_label(candidate);
        if !label.to_lowercase().contains(&query)
            || links
                .iter()
                .any(|link| matches!(link, IssueLink::Task { task_id } if task_id == &candidate.id))
        {
            continue;
        }
        has_matches = true;
        let selected = draft.task_id.as_ref() == Some(&candidate.id);
        let label = row![task_status_marker(candidate.status), wrapped(label, 13)]
            .spacing(8)
            .align_y(Alignment::Center);
        choices = choices.push(property_rows::choice(
            label,
            selected,
            editable.then(|| message(Event::Pick(candidate.id.clone()))),
        ));
    }
    if !has_matches {
        choices = choices.push(container(muted(i18n.__("无匹配选项"))).padding([7, 0]));
    }
    choices.into()
}

fn web_form<'a>(i18n: I18n, draft: &'a Draft, editable: bool) -> Element<'a, Message> {
    let mut url = settings_text_input("https://", &draft.url).width(Length::Fill);
    let mut title = settings_text_input("", &draft.title).width(Length::Fill);
    let mut note = settings_text_editor(&draft.note).height(100);
    if editable {
        url = url.on_input(|value| message(Event::Url(value)));
        title = title.on_input(|value| message(Event::Title(value)));
        note = note.on_action(|action| message(Event::Note(action)));
    }
    column![
        column![settings_field_label(i18n.__("网址")), url].spacing(5),
        column![settings_field_label(i18n.__("链接文字")), title].spacing(5),
        column![settings_field_label(i18n.__("备注（选填）")), note].spacing(5),
    ]
    .spacing(12)
    .width(Length::Fill)
    .into()
}

fn task_label(task: &Task) -> String {
    let title = task_title(task);
    if title == task.id { title } else { format!("{} · {title}", task.id) }
}

fn wrapped<'a>(value: impl Into<String>, size: u16) -> Text<'a> {
    text(value.into()).size(f32::from(size)).wrapping(text::Wrapping::WordOrGlyph)
}

fn message(value: Event) -> Message {
    event(DetailEvent::IssueLinks(value))
}
