use super::list_bulk::selected_tasks;
use crate::app::message::TaskBoardMessage as Board;
use crate::app::views::task_board::LIST_BULK_INPUT_ID;
use crate::app::{App, Message, Screen};
use desktop_task_board::bulk::{ListBulkAction, ListBulkPicker as Picker};
use desktop_task_board::detail::subtasks::shared;
use desktop_task_board::work_views::{TaskBoardViewMode, WorkProjectTab};
use iced::{Task, widget::text_editor};
use vw_api_agent_scheduler::AgentSchedulerTaskPropertyValue as Value;

pub(crate) fn delete_count(app: &App) -> usize {
    if editor_ready(app) && app.task_board.list_bulk_picker == Some(Picker::Delete) {
        selected_tasks(app).len()
    } else {
        0
    }
}

pub(super) fn title_color_open(app: &App) -> bool {
    editor_ready(app)
        && app.task_board.list_bulk_picker == Some(Picker::TitleColor)
        && !selected_tasks(app).is_empty()
}

pub(super) fn update(app: &mut App, message: &Board) -> Option<Task<Message>> {
    let ready = editor_ready(app);
    let editor = &app.task_board.list_bulk_picker;
    let cell_editor = app.task_board.list_cell_picker.as_ref().map(|(_, picker)| picker);
    let editing_property = ready && matches!(editor.as_ref().or(cell_editor), Some(Picker::Property(_)));
    match message {
        Board::ShowListBulkPicker(picker) => return Some(show(app, picker.as_ref())),
        Board::ShowListCellPicker { task_id, picker } => {
            return Some(show_cell(app, task_id, picker));
        }
        Board::SearchListBulkPicker(query) => {
            if ready && editor.as_ref().or(cell_editor).is_some() {
                app.task_board.list_bulk_query.clone_from(query);
            }
        }
        Board::SetListBulkCalendarMonth(month) => {
            if ready
                && matches!(
                    editor.as_ref().or(cell_editor),
                    Some(Picker::DueDate | Picker::StartCalendar | Picker::Property(_))
                )
            {
                app.task_board.list_bulk_calendar_month = Some(*month);
            }
        }
        Board::DraftListBulkProperty(value) => {
            if editing_property {
                app.task_board.list_bulk_property_draft = Some(value.clone());
            }
        }
        Board::EditListBulkPropertyText(action) => {
            if editing_property {
                app.task_board.list_bulk_property_text.perform(action.clone());
                if action.is_edit() {
                    let text = app.task_board.list_bulk_property_text.text();
                    app.task_board.list_bulk_property_draft =
                        Some((!text.trim().is_empty()).then_some(Value::Text(text)));
                }
            }
        }
        Board::SubmitListBulkProperty | Board::AppendListBulkPropertyItem(_) => {
            if editing_property {
                let item = match message {
                    Board::AppendListBulkPropertyItem(item) => Some(item.as_str()),
                    _ => None,
                };
                return Some(save_property(app, item));
            }
        }
        _ => return None,
    }
    Some(Task::none())
}

pub(super) fn editor_ready(app: &App) -> bool {
    app.navigation_tabs.screen == Screen::TaskBoard
        && app.task_board.work_display_mode().supports_bulk_editing()
        && app
            .task_board
            .work_project
            .as_ref()
            .is_none_or(|project| project.tab == WorkProjectTab::Tasks)
        && app.task_board.task_board_viewing_logs.is_none()
        && app.task_board.work_log.is_none()
        && app.task_board.list_bulk_pending.is_none()
}

pub(super) fn cell_ready(app: &App) -> bool {
    editor_ready(app)
        && matches!(
            app.task_board.work_display_mode(),
            TaskBoardViewMode::List | TaskBoardViewMode::Table
        )
        && !app.navigation_panels.show_system_settings
        && !app.task_board.task_board_create_modal_open
        && !app.task_board.task_board_settings_modal_open
}

fn show_cell(app: &mut App, task_id: &str, picker: &Picker) -> Task<Message> {
    if !cell_ready(app) {
        return Task::none();
    }
    let Some(task) = super::list_bulk::editable_cell_task(app, task_id, picker) else {
        return Task::none();
    };
    let title = (*picker == Picker::Title).then(|| {
        if task.description.trim().is_empty() {
            desktop_task_board::board::full_task_title(task).to_owned()
        } else {
            task.description.trim().to_owned()
        }
    });
    let property = match picker {
        Picker::Property(id) => task.properties.get(id).cloned(),
        _ => None,
    };
    app.task_board.close_list_bulk_picker();
    app.task_board.list_cell_picker = Some((task_id.to_owned(), picker.clone()));
    if let Some(title) = title {
        app.task_board.list_bulk_query = title;
    }
    load_property_input(app, property.as_ref());
    activate(app, picker)
}

fn show(app: &mut App, picker: Option<&Picker>) -> Task<Message> {
    app.task_board.close_list_bulk_picker();
    let Some(picker) = picker.filter(|_| editor_ready(app)) else {
        return Task::none();
    };
    let tasks = selected_tasks(app);
    if tasks.is_empty() {
        return Task::none();
    }
    if *picker == Picker::TitleColor {
        let color = shared(&tasks, |task| task.title_color).flatten();
        app.task_board.list_bulk_query = crate::app::views::task_board::title_color::draft_value(color);
    } else if let Picker::Property(id) = picker {
        if !app
            .task_board
            .task_properties
            .iter()
            .any(|property| property.id == *id && !property.archived)
        {
            return Task::none();
        }
        let current = shared(&tasks, |task| task.properties.get(id)).flatten().cloned();
        load_property_input(app, current.as_ref());
    }
    app.task_board.list_bulk_picker = Some(picker.clone());
    activate(app, picker)
}

fn activate(app: &mut App, picker: &Picker) -> Task<Message> {
    let board = &mut app.task_board;
    board.task_board_context_menu = None;
    board.work_toolbar_menu = None;
    board.work_table_columns_menu = None;
    board.work_sidebar_menu = None;
    if matches!(
        picker,
        Picker::Title
            | Picker::TaskType
            | Picker::Status
            | Picker::Assignee
            | Picker::Labels
            | Picker::Parent
            | Picker::Property(_)
    ) {
        iced::widget::operation::focus(LIST_BULK_INPUT_ID)
    } else {
        Task::none()
    }
}

fn load_property_input(app: &mut App, current: Option<&Value>) {
    match current {
        Some(Value::Text(text)) => {
            app.task_board.list_bulk_property_text = text_editor::Content::with_text(text);
        }
        Some(Value::Date(date)) => {
            app.task_board.list_bulk_calendar_month = date.parse().ok();
        }
        _ => {}
    }
}

fn save_property(app: &mut App, append: Option<&str>) -> Task<Message> {
    let board = &app.task_board;
    let (field_id, task_id) = match (&board.list_bulk_picker, &board.list_cell_picker) {
        (_, Some((id, Picker::Property(field)))) => (field, Some(id.clone())),
        (Some(Picker::Property(field)), _) => (field, None),
        _ => return Task::none(),
    };
    if !board.task_properties.iter().any(|property| property.id == *field_id && !property.archived)
    {
        return Task::none();
    }
    let action = if let Some(item) = append {
        ListBulkAction::AppendPropertyItem { field_id: field_id.clone(), item: item.to_owned() }
    } else {
        let Some(value) = board.list_bulk_property_draft.clone() else {
            return Task::none();
        };
        ListBulkAction::SetProperty { field_id: field_id.clone(), value }
    };
    let message = match task_id {
        Some(task_id) => Board::ApplyListCellAction { task_id, action },
        None => Board::ApplyListBulkAction(action),
    };
    super::update(app, message)
}
