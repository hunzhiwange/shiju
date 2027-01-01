use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_task_board::board::{BoardSlots, BoardView, DisplayView};
use desktop_task_board::bulk::ListBulkPicker;
use desktop_task_board::state::WorkProjectSnapshot;
use desktop_task_board::work_views::{
    BuiltinWorkView, KanbanGrouping, TaskBoardViewMode, WorkSort, WorkViewFilter,
};
use std::rc::Rc;
mod list_bulk;
pub(super) use list_bulk::with_list_bulk_modal;

impl From<TaskBoardMessage> for Message {
    fn from(message: TaskBoardMessage) -> Self {
        Self::TaskBoard(Box::new(message))
    }
}
// The focused board owns the edit controls. Other visible boards keep
// rendering their own filters, projects and display mode.
#[derive(Clone, Copy)]
struct Surface<'a> {
    app: &'a App,
    board: &'a desktop_task_board::state::State,
    path: &'a str,
    focused: bool,
}

fn current(app: &App) -> Surface<'_> {
    Surface {
        app,
        board: &app.task_board,
        path: app.board_project().as_deref().unwrap_or_default(),
        focused: true,
    }
}

fn view(surface: Surface<'_>) -> BoardView<'_, Message> {
    let Surface { app, board, path, focused } = surface;
    BoardView {
        foreign_project_path: None,
        task_visible: Some(Rc::new(move |task| {
            board.work_task_visible(path, task, super::configured_work_agent(app, task))
        })),
        task_board_settings: &board.task_board_settings,
        task_labels: &board.task_labels,
        task_releases: &board.task_releases,
        task_modules: &board.task_modules,
        task_board_tasks: &board.task_board_tasks,
        task_parent_ids: &board.task_parent_ids,
        task_board_selected_tasks: &board.task_board_selected_tasks,
        task_board_bulk_active_status: board.task_board_bulk_active_status,
        task_board_bulk_priority_input: &board.task_board_bulk_priority_input,
        task_board_dragging: if focused { &board.task_board_dragging } else { &None },
        cursor_position: app.cursor_position,
        task_board_context_menu: if focused { &board.task_board_context_menu } else { &None },
        task_board_column_has_vertical_scrollbar: &board.task_board_column_has_vertical_scrollbar,
        desktop_locale: app.general_settings.desktop_locale,
        slots: if !focused {
            BoardSlots {
                bulk_catalog: Rc::new(|_| iced::widget::Space::new().into()),
                list_bulk_toolbar: Rc::new(|_| iced::widget::Space::new().into()),
                list_cell_editor: None,
                table_column_picker: None,
                context_menu: Rc::new(|_| iced::widget::Space::new().into()),
            }
        } else {
            BoardSlots {
                bulk_catalog: Rc::new(move |status| bulk_catalog(app, status)),
                list_bulk_toolbar: Rc::new(move |tasks| list_bulk::toolbar(app, tasks)),
                list_cell_editor: Some(Rc::new(move |task, picker, value, width| {
                    list_bulk::cell(app, task, picker, value, width)
                })),
                table_column_picker: Some(Rc::new(move |project_path| {
                    super::work_display::header_column_picker(app, project_path)
                })),
                context_menu: Rc::new(move |task| {
                    super::modals::build_context_menu(
                        crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
                        task,
                    )
                }),
            }
        },
    }
}

fn project_view<'a>(
    surface: Surface<'a>,
    project: &'a WorkProjectSnapshot,
) -> BoardView<'a, Message> {
    let Surface { app, board, .. } = surface;
    BoardView {
        foreign_project_path: Some(&project.directory),
        task_visible: Some(Rc::new(move |task| {
            board.work_project_task_visible(project, task, super::configured_work_agent(app, task))
        })),
        task_board_settings: &project.settings,
        task_labels: &project.read_model.labels,
        task_releases: &project.read_model.releases,
        task_modules: &project.read_model.modules,
        task_board_tasks: &project.tasks,
        task_parent_ids: &project.task_parent_ids,
        task_board_selected_tasks: empty_set(),
        task_board_bulk_active_status: None,
        task_board_dragging: &None,
        task_board_context_menu: &None,
        task_board_column_has_vertical_scrollbar: empty_scrollbars(),
        ..view(surface)
    }
}

fn empty_set() -> &'static std::collections::HashSet<String> {
    static EMPTY: std::sync::LazyLock<std::collections::HashSet<String>> =
        std::sync::LazyLock::new(std::collections::HashSet::new);
    &EMPTY
}

fn empty_scrollbars() -> &'static std::collections::HashMap<desktop_task_model::TaskStatus, bool> {
    static EMPTY: std::sync::LazyLock<
        std::collections::HashMap<desktop_task_model::TaskStatus, bool>,
    > = std::sync::LazyLock::new(std::collections::HashMap::new);
    &EMPTY
}

pub fn build_work_display(app: &App) -> iced::Element<'_, Message> {
    build(current(app))
}

pub(in crate::app) fn parked_display<'a>(
    app: &'a App,
    board: &'a desktop_task_board::state::State,
    path: &'a str,
) -> iced::Element<'a, Message> {
    build(Surface { app, board, path, focused: false })
}

fn build(surface: Surface<'_>) -> iced::Element<'_, Message> {
    use iced::Length;
    use iced::widget::{column, container, scrollable, text};

    let Surface { app, board, .. } = surface;
    let global = board.work_project.is_none();
    let foreign_projects = board
        .work_project_snapshots
        .iter()
        .filter(|project| {
            global
                && project.tasks.iter().any(|task| {
                    board.work_project_task_visible(
                        project,
                        task,
                        super::configured_work_agent(app, task),
                    )
                })
        })
        .collect::<Vec<_>>();
    if board.task_board_loading && board.task_board_tasks.is_empty() && foreign_projects.is_empty()
    {
        let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
        return container(text(i18n.__("正在加载任务…")).size(13))
            .center_x(Length::Fill)
            .padding(24)
            .into();
    }
    let local_path = surface.path;
    let local_label = desktop_workspace::basic::display_name_for_path(
        &app.workspace_state.recent_projects_meta,
        local_path,
    );
    if board.work_display_mode() == TaskBoardViewMode::Detailed {
        let mut projects = std::iter::once((local_path, local_label, local_tasks(surface)))
            .chain(foreign_projects.into_iter().map(|project| {
                (
                    project.directory.as_str(),
                    super::project::snapshot_name(app, project),
                    detailed_project_tasks(surface, project),
                )
            }))
            .filter(|(_, _, tasks)| !tasks.is_empty())
            .collect::<Vec<_>>();
        projects.sort_by(|left, right| left.0.cmp(right.0));
        return super::work_display::detailed_view(
            app,
            board,
            local_path,
            surface.focused,
            projects,
        );
    }

    let local_display = display(surface, None, local_label.clone());
    let local_board = || {
        desktop_task_board::board::build_work_display(&view(surface), local_display, |_| {
            iced::widget::Space::new().into()
        })
    };
    let has_local = board.task_board_tasks.iter().any(|task| {
        board.work_task_visible(local_path, task, super::configured_work_agent(app, task))
    });
    if foreign_projects.is_empty() {
        return local_board();
    }
    if !has_local && foreign_projects.len() == 1 {
        let project = foreign_projects[0];
        let (label, surface) = project_display(surface, project);
        return column![project_heading(label), surface].spacing(6).height(Length::Fill).into();
    }

    let mut sections = column![].spacing(14).width(Length::Fill);
    if has_local {
        sections = sections.push(project_section(local_label, local_board()));
    }
    for project in foreign_projects {
        let (label, surface) = project_display(surface, project);
        sections = sections.push(project_section(label, surface));
    }
    scrollable(container(sections).padding([0, 7]))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(4).scroller_width(4),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn project_display<'a>(
    surface: Surface<'a>,
    project: &'a WorkProjectSnapshot,
) -> (String, iced::Element<'a, Message>) {
    let label = super::project::snapshot_name(surface.app, project);
    let display = display(surface, Some(project), label.clone());
    let surface = desktop_task_board::board::build_work_display(
        &project_view(surface, project),
        display,
        |_| iced::widget::Space::new().into(),
    );
    (label, surface)
}

fn project_heading(label: String) -> iced::Element<'static, Message> {
    iced::widget::container(iced::widget::text(label).size(14)).padding([4, 7]).into()
}

fn project_section<'a>(
    label: String,
    board: iced::Element<'a, Message>,
) -> iced::Element<'a, Message> {
    iced::widget::column![
        project_heading(label),
        iced::widget::container(board).height(360).width(iced::Length::Fill),
    ]
    .spacing(6)
    .into()
}

fn display<'a>(
    surface: Surface<'a>,
    project: Option<&'a WorkProjectSnapshot>,
    project_label: String,
) -> DisplayView<'a> {
    let Surface { app, board, focused, .. } = surface;
    let mode = board.work_display_mode();
    let mut options = board.work_display_options().clone();
    let status_board =
        mode == TaskBoardViewMode::Kanban && options.kanban_grouping == KanbanGrouping::Status;
    let has_status_columns = options.has_status_columns(mode);
    let status_filtered = board.work_status_filtered();
    if !has_status_columns || status_filtered {
        options.hidden_statuses.clear();
    }
    if has_status_columns && status_filtered {
        options.hide_empty_statuses = true;
    }
    let allow_legacy_reorder = project.is_none()
        && status_board
        && options.sort == WorkSort::Manual
        && options.show_subtasks
        && board.work_view == BuiltinWorkView::AllTasks
        && board.work_filter == WorkViewFilter::default();
    DisplayView {
        mode,
        options,
        collapsed: &board.collapsed_work_groups,
        agent_labels: app
            .agents_settings
            .entries
            .iter()
            .map(|entry| (entry.key.as_str(), entry.label.as_str()))
            .collect(),
        project_label: Some(project_label),
        show_project_heading: project.is_none()
            && if focused {
                super::project::selected_project_path(app).is_some()
            } else {
                board.work_project.is_some()
            },
        task_properties: project
            .map_or(board.task_properties.as_slice(), |item| item.read_model.properties.as_slice()),
        viewed_at_ms: project.map_or(&board.work_viewed_at_ms, |item| &item.viewed_at_ms),
        status_filtered,
        allow_legacy_reorder,
        list_bulk_pending: focused && project.is_none() && board.list_bulk_pending.is_some(),
        table_hovered_row: board
            .task_table_hovered_row
            .as_deref()
            .filter(|_| focused && project.is_none()),
        table_renaming_row: match &board.list_cell_picker {
            Some((id, ListBulkPicker::Title)) if focused && project.is_none() => Some(id.as_str()),
            _ => None,
        },
    }
}

pub(in crate::app) fn detailed_tasks(app: &App) -> Vec<&desktop_task_model::Task> {
    local_tasks(current(app))
}

fn local_tasks(surface: Surface<'_>) -> Vec<&desktop_task_model::Task> {
    let board = surface.board;
    desktop_task_board::board::detailed_tasks(
        &view(surface),
        board.work_display_options(),
        &board.task_properties,
        &board.work_viewed_at_ms,
    )
}

fn detailed_project_tasks<'a>(
    surface: Surface<'a>,
    project: &'a WorkProjectSnapshot,
) -> Vec<&'a desktop_task_model::Task> {
    desktop_task_board::board::detailed_tasks(
        &project_view(surface, project),
        surface.board.work_display_options(),
        &project.read_model.properties,
        &project.viewed_at_ms,
    )
}

pub(in crate::app) fn detailed_task_visible(app: &App, path: &str, id: &str) -> bool {
    let tasks = if app.board_project().as_deref() == Some(path) {
        detailed_tasks(app)
    } else if app.task_board.work_project.is_none() {
        app.task_board
            .work_project_snapshots
            .iter()
            .find(|project| project.directory == path)
            .map_or_else(Vec::new, |project| detailed_project_tasks(current(app), project))
    } else {
        return false;
    };
    tasks.iter().any(|task| task.id == id)
}

#[cfg(test)]
fn build_kanban_board(app: &App) -> iced::Element<'_, Message> {
    build_work_display(app)
}

#[cfg(test)]
#[path = "board_adapter_tests.rs"]
pub(super) mod board_adapter_tests;

fn bulk_catalog(app: &App, status: desktop_task_model::TaskStatus) -> iced::Element<'_, Message> {
    use super::detail::property_rows as ui;
    use crate::app::components::system_settings_common::*;
    use crate::app::i18n::I18n;
    use desktop_task_board::{bulk::CatalogField, work_views::TaskFlag};
    use desktop_task_model::TaskVersionField;
    use iced::widget::{button, column, row, text};
    use iced::{Alignment, Element};
    use vw_api_agent_scheduler::AgentSchedulerTaskLabelDto;

    let board = &app.task_board;
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let path = app.board_project().as_deref().unwrap_or_default();
    let selected = board
        .task_board_tasks
        .iter()
        .filter(|task| {
            task.status == status
                && board.task_board_selected_tasks.contains(&task.id)
                && board.work_task_visible(path, task, super::configured_work_agent(app, task))
        })
        .collect::<Vec<_>>();
    let flag_enabled = !selected.is_empty() && board.bulk_catalog_pending.is_none();
    let editable =
        selected.iter().copied().filter(|task| !task.archived && !task.deleted).collect::<Vec<_>>();
    let type_enabled = flag_enabled && !editable.is_empty();
    let type_open = board.bulk_catalog_open == Some(CatalogField::TaskType);
    let type_trigger: Element<'_, Message> = button(text(i18n.__("任务类型")).size(12))
        .padding([5, 8])
        .style(rounded_action_btn_style)
        .on_press_maybe(type_enabled.then(|| {
            TaskBoardMessage::ShowBulkCatalog((!type_open).then_some(CatalogField::TaskType)).into()
        }))
        .into();
    let type_control = if type_open && type_enabled {
        let current =
            desktop_task_board::detail::subtasks::shared(&editable, |task| task.task_type);
        let query = &board.bulk_catalog_query;
        let body = column![
            settings_text_input(i18n.__("搜索任务类型"), query)
                .on_input(|value| TaskBoardMessage::SearchBulkCatalog(value).into()),
            ui::task_type_options(i18n, current, query, |task_type| {
                Some(TaskBoardMessage::SetBulkTaskType { status, task_type }.into())
            }),
        ]
        .spacing(6);
        ui::picker_popup(
            type_trigger,
            body,
            230.0,
            TaskBoardMessage::ShowBulkCatalog(None).into(),
            true,
        )
    } else {
        type_trigger
    };
    let mut controls = row![type_control]
        .extend(TaskFlag::ALL.into_iter().map(|flag| {
            let common =
                desktop_task_board::detail::subtasks::shared(&selected, |task| flag.value(task));
            ui::task_flag_select(i18n, flag, common, flag_enabled, move |value| {
                TaskBoardMessage::SetBulkTaskFlag { status, value }.into()
            })
            .width(100)
            .into()
        }))
        .spacing(6)
        .align_y(Alignment::Center);
    if editable.is_empty() {
        return controls.wrap().into();
    }
    for field in [
        CatalogField::Labels,
        CatalogField::Versions(TaskVersionField::Affected),
        CatalogField::Versions(TaskVersionField::Release),
        CatalogField::Modules,
    ] {
        let open = board.bulk_catalog_open == Some(field);
        let (label, prompt, definitions): (_, _, Vec<&AgentSchedulerTaskLabelDto>) = match field {
            CatalogField::TaskType => continue,
            CatalogField::Labels => ("标签", "添加或移除标签…", board.task_labels.iter().collect()),
            CatalogField::Versions(version) => (
                version.label(),
                if version == TaskVersionField::Affected {
                    "添加或移除影响版本…"
                } else {
                    "添加或移除发布版本…"
                },
                board
                    .task_releases
                    .iter()
                    .filter(|release| release.status == board.bulk_release_status)
                    .map(|release| &release.definition)
                    .collect(),
            ),
            CatalogField::Modules => (
                "模块",
                "添加或移除模块…",
                board.task_modules.iter().map(|module| &module.definition).collect(),
            ),
        };
        let enabled = board.bulk_catalog_pending.is_none();
        let toggle = TaskBoardMessage::ShowBulkCatalog((!open).then_some(field));
        let trigger: Element<'_, Message> = button(text(i18n.__(label)).size(12))
            .padding([5, 8])
            .style(rounded_action_btn_style)
            .on_press(toggle.into())
            .into();
        let control = if open {
            let common = editable.first().map_or_else(Vec::new, |first| {
                field
                    .task_ids(first)
                    .unwrap_or_default()
                    .iter()
                    .filter(|id| {
                        editable
                            .iter()
                            .all(|task| field.task_ids(task).unwrap_or_default().contains(id))
                    })
                    .cloned()
                    .collect()
            });
            let input = &board.bulk_catalog_query;
            let choices =
                ui::label_choices(i18n, definitions, &common, input, None, |id, selected| {
                    enabled.then(|| {
                        TaskBoardMessage::SetBulkCatalogEntry { status, field, id, selected }.into()
                    })
                });
            let mut body = column![
                settings_text_input(i18n.__(prompt), input)
                    .on_input(|value| TaskBoardMessage::SearchBulkCatalog(value).into())
            ]
            .spacing(5);
            if let CatalogField::Versions(version) = field {
                body = body.push(desktop_task_board::board::release_tabs(
                    i18n,
                    version,
                    board.bulk_release_status,
                    |status| TaskBoardMessage::PickBulkReleaseStatus(status).into(),
                ));
            }
            let body = body.push(settings_divider()).push(ui::options(choices, 245.0));
            ui::picker_popup(
                trigger,
                body,
                245.0,
                TaskBoardMessage::ShowBulkCatalog(None).into(),
                true,
            )
        } else {
            trigger
        };
        controls = controls.push(control);
    }
    controls.wrap().into()
}
