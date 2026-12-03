use super::super::{detail, style};
use crate::app::components::system_settings_common::{settings_divider, settings_muted_text_style};
use crate::app::components::workbench_sidebar::with_sidebar_divider;
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_task_board::board::{task_status_marker, task_title, task_title_color};
use desktop_task_board::state::WorkDetailedPane;
use desktop_task_board::task_type;
use desktop_task_model::Task;
use desktop_ui_controls::{
    single_line_label::SingleLineLabel, system_settings_common::settings_divider_style,
    tooltip::tooltip_dark_style,
};
use iced::widget::{
    Space, button, column, container, pane_grid, responsive, row, scrollable, text, tooltip,
};
use iced::{Alignment, Element, Length};

const MIN_LIST_WIDTH: f32 = 156.0;
const MIN_DETAIL_WIDTH: f32 = 334.0;

pub(in crate::app::views::task_board) fn view<'a>(
    app: &'a App,
    tasks: Vec<&'a Task>,
    project_name: String,
    other_projects: Vec<(&'a str, String, Vec<&'a Task>)>,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let selected = board.task_board_viewing_logs.as_ref().filter(|_| board.work_detail_inline);
    if tasks.is_empty() && other_projects.is_empty() && selected.is_none() {
        return centered_note(i18n.__("暂无任务"));
    }

    let project = app.navigation_tabs.project_path.as_deref().unwrap_or_default();
    let awaiting_detail = !tasks.is_empty();
    let list = move || task_list(i18n, project, &project_name, &tasks, &other_projects, selected);
    let detail = move || match selected {
        Some(task) => detail::inline_view(app, task),
        None if awaiting_detail => centered_note(i18n.__("正在加载任务…")),
        None => centered_note(i18n.__("请选择任务")),
    };
    responsive(move |size| {
        if size.width < MIN_LIST_WIDTH + MIN_DETAIL_WIDTH {
            return column![
                container(list()).height(Length::FillPortion(1)),
                settings_divider(),
                container(detail()).height(Length::FillPortion(3)),
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        }

        let grid = pane_grid::PaneGrid::new(&board.work_detailed_layout, |_, pane, _| {
            let pane = match pane {
                WorkDetailedPane::List => list(),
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
    i18n: I18n,
    project: &str,
    project_name: &str,
    tasks: &[&Task],
    other_projects: &[(&str, String, Vec<&Task>)],
    selected: Option<&Task>,
) -> Element<'a, Message> {
    let content = if tasks.is_empty() && other_projects.is_empty() {
        centered_note(i18n.__("暂无任务"))
    } else {
        let mut rows = column![].spacing(3).width(Length::Fill);
        if !tasks.is_empty() && !other_projects.is_empty() {
            rows = rows.push(project_heading(project_name));
        }
        rows = rows.extend(tasks.iter().map(|task| {
            task_row(i18n, task, selected.is_some_and(|selected| selected.id == task.id),
                TaskBoardMessage::SelectWorkDetailedTask {
                    project_path: project.to_owned(),
                    task_id: task.id.clone(),
                })
        }));
        for (path, name, tasks) in other_projects {
            rows = rows.push(project_heading(name));
            rows = rows.extend(tasks.iter().map(|task| {
                task_row(i18n, task, false, TaskBoardMessage::OpenSidebarProjectTask {
                    project_path: (*path).to_owned(),
                    task_id: task.id.clone(),
                })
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

fn task_row<'a>(i18n: I18n, task: &Task, selected: bool, open: TaskBoardMessage) -> Element<'a, Message> {
    let title = task_title(task);
    let metadata = row![
        task_type::marker(i18n, task.task_type),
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
    let title = tooltip(
        SingleLineLabel::new(title.clone(), 13.0).color_maybe(task_title_color(task)),
        container(text(title).size(12).wrapping(text::Wrapping::WordOrGlyph)).max_width(300),
        tooltip::Position::Bottom,
    )
    .gap(6)
    .padding(7)
    .style(tooltip_dark_style);
    button(column![metadata, title].spacing(3))
        .width(Length::Fill)
        .padding([7, 8])
        .style(move |theme, status| style::task_entry_button(theme, status, selected))
        .on_press(open.into())
        .into()
}

fn centered_note(label: &'static str) -> Element<'static, Message> {
    container(text(label).size(13).style(settings_muted_text_style))
        .center(Length::Fill)
        .padding(14)
        .into()
}
