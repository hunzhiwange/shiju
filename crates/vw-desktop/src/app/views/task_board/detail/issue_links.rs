use super::{discussion, event, heading, icon, muted, property_rows, quiet_action, toolbar_action};
use crate::app::components::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style, settings_close_button, settings_divider,
    settings_field_label, settings_modal_header, settings_modal_layout, settings_muted_text_style,
    settings_select, settings_tab_button, settings_tab_row, settings_text_editor,
    settings_text_input,
};
use crate::app::i18n::I18n;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::board::{task_status_marker, task_title, task_title_color};
use desktop_task_board::detail::Event as DetailEvent;
use desktop_task_board::detail::issue_links::{Draft, Event, Kind, ProjectFilter, TaskTarget};
use desktop_task_board::task_type;
use desktop_task_model::{Task, TaskWorkflow};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::{
    icons::icon_btn_tooltip_style, settings_flexible_row_with_label,
    settings_modal_overlay_with_escape,
};
use iced::widget::{
    Container, Space, Text, button, column, container, hover, opaque, row, text, tooltip,
};
use iced::{Alignment, Element, Length, Theme};
use std::time::Duration;
use vw_api_agent_scheduler::AgentSchedulerTaskIssueLink as IssueLink;

const REMOVE_ACTION_SIZE: u32 = 24;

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
    let (glyph, title, web_details, open, kind, status, title_color) = match link {
        IssueLink::Task { task_id, project_id } => {
            let target = if project_id.is_none() {
                app.task_board
                    .task_board_tasks
                    .iter()
                    .find(|task| task.id == *task_id && !task.deleted)
            } else {
                None
            };
            let status = target
                .map(|task| {
                    if task.archived {
                        i18n.__("已归档").to_owned()
                    } else {
                        property_rows::workflow_status_label(i18n, task.status, workflow)
                    }
                })
                .or_else(|| project_id.as_ref().map(|_| i18n.__("跨项目").to_owned()));
            let open = idle.then(|| match project_id {
                Some(project_id) => message(Event::OpenProjectTask {
                    project_id: project_id.clone(),
                    task_id: task_id.clone(),
                }),
                None => event(DetailEvent::OpenRelated(task_id.clone())),
            });
            (
                Icon::Link45Deg,
                target.map_or_else(|| task_id.clone(), task_label),
                None,
                open,
                target.map(|task| task.task_type),
                status,
                target.and_then(task_title_color),
            )
        }
        IssueLink::Web { url, title, note } => (
            Icon::Globe,
            title.clone(),
            Some((url, note)),
            Some(message(Event::OpenWeb(url.clone()))),
            None,
            None,
            None,
        ),
    };
    let enabled = open.is_some();
    let mut preview = column![wrapped(title.clone(), 13)].spacing(3);
    if let Some(kind) = kind {
        preview = preview.push(task_type::badge(i18n, kind));
    }
    let title = SingleLineLabel::new(title, 13.0).color_maybe(title_color);
    let title = if web_details.is_some() {
        container(title.shrink()).max_width(180)
    } else {
        container(title)
    }
    .style(move |theme: &Theme| container::Style {
        text_color: Some(if enabled { theme.palette().primary } else { theme.palette().text }),
        ..Default::default()
    });
    let marker: Element<'_, Message> = kind.map_or_else(|| icon(glyph).into(), task_type::icon);
    let mut label = row![title].spacing(8).align_y(Alignment::Center);
    if let Some((url, note)) = web_details {
        preview = preview.push(muted(url.as_str()).wrapping(text::Wrapping::WordOrGlyph));
        let summary = if note.is_empty() {
            url.clone()
        } else {
            preview = preview.push(wrapped(note.as_str(), 13));
            format!("{url} · {note}")
        };
        label = label.push(
            muted_line(SingleLineLabel::new(summary, 12.0).shrink())
                .width(Length::Fill)
                .align_x(Alignment::End),
        );
    }
    let preview = container(preview).max_width(380).padding([4, 7]).style(icon_btn_tooltip_style);
    let label = tooltip(label, preview, tooltip::Position::Top)
        .delay(Duration::from_millis(400))
        .gap(5)
        .padding(0);
    let link_button = button(row![marker, label].spacing(8).align_y(Alignment::Center))
        .width(Length::Fill)
        .padding([5, 7])
        .style(quiet_action)
        .on_press_maybe(open);
    let mut line = row![link_button].spacing(6).align_y(Alignment::Center).width(Length::Fill);
    if let Some(status) = status {
        line = line.push(
            muted_line(SingleLineLabel::new(status, 12.0).shrink())
                .max_width(110)
                .padding(iced::Padding::ZERO.right(7)),
        );
    }
    if !editable {
        return line.into();
    }
    let remove = discussion::with_tooltip(
        button(icon(Icon::X))
            .width(REMOVE_ACTION_SIZE)
            .height(REMOVE_ACTION_SIZE)
            .padding(5)
            .style(|theme: &Theme, status| {
                let mut style = rounded_action_btn_style(theme, status);
                let background = theme.extended_palette().background;
                let color = match status {
                    button::Status::Hovered => background.weak.color,
                    button::Status::Pressed => background.strong.color,
                    _ => background.base.color,
                };
                style.background = Some(color.into());
                style.border = iced::border::rounded(5);
                style
            })
            .on_press_maybe(idle.then(|| message(Event::Remove(link.clone())))),
        i18n.__("移除链接"),
    );
    hover(
        line,
        container(opaque(remove))
            .height(Length::Fill)
            .align_y(Alignment::Center)
            .padding(iced::Padding::ZERO.left(3)),
    )
}

fn muted_line(label: SingleLineLabel) -> Container<'static, Message> {
    container(label).style(|theme: &Theme| container::Style {
        text_color: settings_muted_text_style(theme).color,
        ..Default::default()
    })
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
    let tabs = settings_tab_row(
        [(Kind::Task, "任务池任务"), (Kind::Web, "网页链接")].into_iter().map(|(kind, label)| {
            settings_tab_button(
                i18n.__(label),
                draft.kind == kind,
                editable.then(|| message(Event::Switch(kind))),
            )
            .into()
        }),
    )
    .width(Length::Fill)
    .wrap();
    let mut header = column![
        settings_modal_header(
            heading(i18n.__("添加链接"), 18),
            settings_close_button(close.clone())
        ),
        form_row(settings_field_label(i18n.__("类型")), tabs),
    ]
    .spacing(12);
    let body = match draft.kind {
        Kind::Task => {
            header = header.push(form_row(
                settings_field_label(i18n.__("项目")),
                project_picker(app, i18n, &draft.project, editable),
            ));
            let mut search =
                settings_text_input(i18n.__("搜索任务…"), &draft.search).width(Length::Fill);
            if editable {
                search = search.on_input(|query| message(Event::Search(query)));
            }
            header = header.push(form_row(settings_field_label(i18n.__("任务")), search));
            form_row(Space::new(), task_picker(app, i18n, task, draft, editable))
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
        .max_width(620)
        .height(440);
    settings_modal_overlay_with_escape(base, close, card)
}

fn project_picker(
    app: &App,
    i18n: I18n,
    selected: &ProjectFilter,
    editable: bool,
) -> Element<'static, Message> {
    let current = &app.task_board.detail.project;
    let other_paths =
        || app.workspace_state.recent_projects.iter().filter(move |path| *path != current);
    let project_name = |path: &str| {
        app.workspace_state
            .recent_projects_meta
            .iter()
            .find(|project| project.path == path)
            .map(|project| project.name.as_str())
    };
    let options = [ProjectFilter::All, ProjectFilter::Current]
        .into_iter()
        .chain(other_paths().cloned().map(ProjectFilter::Other));
    settings_select(options, Some(selected.clone()), |project| {
        message(Event::SelectProject(project))
    })
    .format_labels(|project| {
        let path = match project {
            ProjectFilter::All => return i18n.__("全部项目").to_owned(),
            ProjectFilter::Current => current,
            ProjectFilter::Other(path) => path,
        };
        match project_name(path) {
            Some(name)
                if std::iter::once(current)
                    .chain(other_paths())
                    .filter(|path| project_name(path) == Some(name))
                    .count()
                    == 1 =>
            {
                name.to_owned()
            }
            _ => path.clone(),
        }
    })
    .width(Length::Fill)
    .disabled(!editable)
    .into()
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
    let show_all = draft.project == ProjectFilter::All;
    let projects = draft
        .project_tasks
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .map(Vec::as_slice)
        .unwrap_or_default();
    let loading = draft.project != ProjectFilter::Current && draft.project_tasks.is_none();
    let problem = match &draft.project_tasks {
        Some(Err(_)) => Some("任务加载失败，重试"),
        Some(Ok(_)) if projects.iter().any(|project| project.tasks.is_none()) => {
            Some("部分项目的任务加载失败，重试")
        }
        _ => None,
    };
    let mut choices = column![].spacing(5).width(Length::Fill);
    if loading {
        choices = choices.push(muted(i18n.__("加载中…")));
    } else if let Some(problem) = problem {
        choices = choices.push(
            button(text(i18n.__(problem)).size(13))
                .padding([6, 10])
                .style(rounded_action_btn_style)
                .on_press_maybe(
                    editable.then(|| message(Event::SelectProject(draft.project.clone()))),
                ),
        );
    }
    let name_for_path = |path: &str| {
        desktop_workspace::basic::display_name_for_path(
            &app.workspace_state.recent_projects_meta,
            path,
        )
    };
    let current = (show_all || draft.project == ProjectFilter::Current).then(|| {
        (
            None,
            show_all.then(|| name_for_path(&app.task_board.detail.project)),
            app.task_board.task_board_tasks.as_slice(),
        )
    });
    let remote = projects.iter().filter_map(|project| {
        let tasks = project.tasks.as_deref()?;
        let name = show_all.then(|| {
            project
                .name
                .as_ref()
                .filter(|name| !name.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| name_for_path(&project.directory))
        });
        Some((Some(&project.project_id), name, tasks))
    });
    let query = draft.search.trim().to_lowercase();
    let mut has_matches = false;
    for (project_id, name, tasks) in current.into_iter().chain(remote) {
        for candidate in tasks {
            if candidate.deleted || (project_id.is_none() && candidate.id == task.id) {
                continue;
            }
            let label = task_label(candidate);
            if !label.to_lowercase().contains(&query)
                || links.iter().any(|link| {
                    matches!(link, IssueLink::Task { task_id, project_id: target }
                    if target.as_ref() == project_id && task_id == &candidate.id)
                })
            {
                continue;
            }
            has_matches = true;
            let target =
                TaskTarget { project_id: project_id.cloned(), task_id: candidate.id.clone() };
            let selected = draft.target.as_ref() == Some(&target);
            let mut label =
                column![wrapped(label, 13).color_maybe(task_title_color(candidate))].spacing(2);
            if let Some(name) = &name {
                label = label.push(muted_line(SingleLineLabel::new(name.clone(), 12.0).shrink()));
            }
            let label = row![
                task_type::marker(i18n, candidate.task_type),
                task_status_marker(candidate.status),
                label,
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            choices = choices.push(property_rows::choice(
                label,
                selected,
                editable.then(|| message(Event::Pick(target))),
            ));
        }
    }
    if !has_matches && !loading && problem.is_none() {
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
    let note = desktop_ui_controls::selectable_text::with_text_area_menu(
        i18n, &draft.note, note,
    );
    column![
        form_row(settings_field_label(i18n.__("网址")), url),
        form_row(settings_field_label(i18n.__("链接文字")), title),
        form_row(settings_field_label(i18n.__("备注（选填）")), note),
    ]
    .spacing(12)
    .width(Length::Fill)
    .into()
}

fn form_row<'a>(
    label: impl Into<Element<'a, Message>>,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    settings_flexible_row_with_label(container(label.into()).width(128), 460.0, control)
        .padding(0)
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
