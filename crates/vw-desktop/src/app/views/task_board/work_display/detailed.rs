use super::super::{detail, style, work_sidebar::with_task_tooltip};
use crate::app::components::sidebar_divider::with_sidebar_divider;
use crate::app::components::system_settings_common::{settings_divider, settings_muted_text_style};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_task_board::board::{task_status_marker, task_title, task_title_color};
use desktop_task_board::state::WorkDetailedPane;
use desktop_task_board::task_type;
use desktop_task_board::work_views::SidebarProjectTask;
use desktop_task_model::Task;
use desktop_ui_controls::{
    single_line_label::SingleLineLabel, system_settings_common::settings_divider_style,
};
use iced::widget::{
    Space, button, column, container, pane_grid, responsive, row, scrollable, text, tooltip,
};
use iced::{Alignment, Element, Length};

const MIN_LIST_WIDTH: f32 = 156.0;
const MIN_DETAIL_WIDTH: f32 = 334.0;

pub(in crate::app::views::task_board) fn view<'a>(
    app: &'a App,
    board: &'a desktop_task_board::state::State,
    project: &'a str,
    focused: bool,
    projects: Vec<(&'a str, String, Vec<&'a Task>)>,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let selected = board.task_board_viewing_logs.as_ref().filter(|_| board.work_detail_inline);
    if projects.is_empty() && selected.is_none() {
        return centered_note(i18n.__("暂无任务"));
    }

    let awaiting_detail = projects.iter().any(|(path, _, _)| *path == project);
    let list = move |position| task_list(app, board, i18n, project, &projects, selected, position);
    let detail = move || match selected {
        Some(task) if focused => detail::view(app, task),
        Some(task) => container(
            column![text(task_title(task)).size(16), text(task.prompt.as_str()).size(14),]
                .spacing(12),
        )
        .padding(16)
        .clip(true)
        .into(),
        None if awaiting_detail => centered_note(i18n.__("正在加载任务…")),
        None => centered_note(i18n.__("请选择任务")),
    };
    responsive(move |size| {
        if size.width < MIN_LIST_WIDTH + MIN_DETAIL_WIDTH {
            return column![
                container(list(tooltip::Position::Bottom)).height(Length::FillPortion(1)),
                settings_divider(),
                container(detail()).height(Length::FillPortion(3)),
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        }

        let grid = pane_grid::PaneGrid::new(&board.work_detailed_layout, |_, pane, _| {
            let pane = match pane {
                WorkDetailedPane::List => list(tooltip::Position::Right),
                WorkDetailedPane::Detail => row![
                    container(Space::new())
                        .width(1)
                        .height(Length::Fill)
                        .style(settings_divider_style),
                    detail(),
                ]
                .into(),
            };
            pane_grid::Content::new(
                container(pane).width(Length::Fill).height(Length::Fill).clip(true),
            )
        });
        let min_ratio = MIN_LIST_WIDTH / size.width;
        let max_ratio = (1.0 - MIN_DETAIL_WIDTH / size.width).min(0.5).max(min_ratio);
        with_sidebar_divider(grid, move |mut event| {
            event.ratio = event.ratio.clamp(min_ratio, max_ratio);
            TaskBoardMessage::ResizeWorkDetailed(event).into()
        })
        .spacing(0)
        .min_size(MIN_LIST_WIDTH)
        .into()
    })
    .into()
}

fn task_list<'a>(
    app: &App,
    board: &desktop_task_board::state::State,
    i18n: I18n,
    project: &str,
    projects: &[(&str, String, Vec<&Task>)],
    selected: Option<&Task>,
    position: tooltip::Position,
) -> Element<'a, Message> {
    let content = if projects.is_empty() {
        centered_note(i18n.__("暂无任务"))
    } else {
        let mut rows = column![].spacing(3).width(Length::Fill);
        for (path, name, tasks) in projects {
            let current = *path == project;
            let snapshot = if current {
                None
            } else {
                board.work_project_snapshots.iter().find(|snapshot| snapshot.directory == *path)
            };
            let workflow = snapshot
                .map_or(&board.task_board_settings, |snapshot| &snapshot.settings)
                .workflow();
            if projects.len() > 1 || !current {
                rows = rows.push(project_heading(name));
            }
            rows = rows.extend(tasks.iter().map(|task| {
                let unread = snapshot.map_or_else(
                    || {
                        board.work_prefs_project.as_deref() == Some(*path)
                            && board.work_task_unread(&task.id)
                    },
                    |snapshot| !snapshot.read_task_ids.contains(&task.id),
                );
                let button = task_row(
                    task,
                    current && selected.is_some_and(|selected| selected.id == task.id),
                    TaskBoardMessage::SelectWorkDetailedTask {
                        project_path: (*path).to_owned(),
                        task_id: task.id.clone(),
                    },
                );
                let preview = SidebarProjectTask::from_task(task, unread, workflow.as_ref());
                with_task_tooltip(app, button, preview, position)
            }));
        }
        scrollable(container(rows).width(Length::Fill).padding([4.0, style::SCROLL_INSET]))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };
    container(content).width(Length::Fill).height(Length::Fill).style(style::sidebar_surface).into()
}

fn project_heading(label: &str) -> Element<'static, Message> {
    container(SingleLineLabel::new(label.to_owned(), 12.0))
        .padding([6, 8])
        .style(|theme| container::Style {
            text_color: settings_muted_text_style(theme).color,
            ..Default::default()
        })
        .into()
}

fn task_row<'a>(
    task: &Task,
    selected: bool,
    open: TaskBoardMessage,
) -> button::Button<'a, Message> {
    let metadata = row![
        task_type::icon(task.task_type),
        container(SingleLineLabel::new(task.id.clone(), 12.0)).style(|theme| {
            container::Style {
                text_color: settings_muted_text_style(theme).color,
                ..Default::default()
            }
        }),
        task_status_marker(task.status),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .width(Length::Fill);
    let title = SingleLineLabel::new(task_title(task), 13.0).color_maybe(task_title_color(task));
    button(column![metadata, title].spacing(3))
        .width(Length::Fill)
        .padding([7, 8])
        .style(move |theme, status| style::task_entry_button(theme, status, selected))
        .on_press(open.into())
}

fn centered_note(label: &'static str) -> Element<'static, Message> {
    container(text(label).size(13).style(settings_muted_text_style))
        .center(Length::Fill)
        .padding(14)
        .into()
}
