use crate::app::message::ViewMessage;
use crate::app::resource_tabs;
use crate::app::{App, AppTab, Message, Screen};
use crate::app::state::TaskBoardDetailTab;
use desktop_task_board as taskboard;
use taskboard::detail::{Field, PROPERTY_INPUT_ID, PropertySubmission};
use taskboard::work_views::{BuiltinWorkView, TaskBoardViewMode, WorkProjectTab, WorkProjectView};

use super::helpers::*;
use super::*;

#[path = "update/detail.rs"]
mod detail_update;
#[path = "update/native_edit.rs"]
mod native_edit;
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) use detail_update::{decode_inline_image, prepare_file, preview_bytes, save_bytes};
#[path = "update/history.rs"]
mod history;
pub(crate) use history::{HistoryPage, history_navigation_blocked};
#[path = "update/creation.rs"]
mod creation;
#[path = "update/import.rs"]
mod import;
pub(in crate::app) use creation::attachments::is_supported_image_attachment;
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) use creation::attachments::read_clipboard_for_attachments;
#[path = "update/form_prompt.rs"]
mod form_prompt;
#[path = "update/list_bulk.rs"]
mod list_bulk;
#[path = "update/list_bulk_editor.rs"]
mod list_bulk_editor;
pub(crate) use list_bulk::{list_bulk_parent_candidates, list_bulk_parent_open};
pub(crate) use list_bulk_editor::delete_count as list_bulk_delete_count;
#[path = "update/sidebar_projects.rs"]
mod sidebar_projects;
#[path = "update/work_projects.rs"]
mod work_projects;
#[path = "update/work_project_activity.rs"]
mod work_project_activity;
#[path = "update/work_project_progress.rs"]
mod work_project_progress;
#[path = "update/work_project_properties.rs"]
mod work_project_properties;
#[path = "update/project_access.rs"]
mod project_access;
pub(in crate::app) use work_project_properties::project_lead_member;
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) use work_project_properties::shift_project_calendar_month;
#[path = "update/work_log.rs"]
mod work_log;

#[path = "update/execution_results.rs"]
mod execution_results_update;
#[path = "update/execution.rs"]
mod execution_update;
#[path = "update/execution_sessions.rs"]
mod execution_sessions;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn home_project(app: &App) -> Option<String> {
    let recent = &app.workspace_state.recent_projects;
    let board_project = app
        .navigation_tabs
        .open_tabs
        .iter()
        .find(|tab| tab.id == TAB_ID)
        .and_then(|tab| tab.project_path.as_ref())
        .filter(|path| recent.contains(path));
    board_project
        .into_iter()
        .chain(recent)
        .find(|path| std::path::Path::new(path.as_str()).is_dir())
        .cloned()
}

fn open_tab(app: &mut App, project_path: String) -> iced::Task<Message> {
    resource_tabs::board::runtime::leave(app);
    let navigation = &mut app.navigation_tabs;
    if let Some(tab) = navigation.open_tabs.iter_mut().find(|tab| tab.id == TAB_ID) {
        if tab.project_path.as_deref() != Some(project_path.as_str()) {
            app.task_board.work_project = None;
        }
        tab.project_path = Some(project_path);
    } else {
        let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
        navigation.open_tabs.push(AppTab {
            id: TAB_ID.into(),
            title: i18n.__("任务池").into(),
            screen: Screen::TaskBoard,
            project_path: Some(project_path),
        });
    }
    app.navigation_panels.show_system_settings = false;
    crate::app::message::view::update(app, ViewMessage::TabSelected(TAB_ID.into()))
}

fn switch_board_project(app: &mut App, path: &str) -> iced::Task<Message> {
    if let Some(switch) = resource_tabs::board::switch_project(app, path) {
        return switch;
    }
    let project = app.open_project_and_index(path.to_owned());
    iced::Task::batch([project, open_tab(app, path.to_owned())])
}

fn open_work_project(app: &mut App, path: &str, tab: Option<WorkProjectTab>) -> iced::Task<Message> {
    if !std::path::Path::new(path).is_dir() {
        return work_project_unavailable(app);
    }
    let same_project = app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() == Some(path);
    let same_board = app.task_board_active() && same_project;
    app.task_board.work_log = None;
    let close_employees = set_employee_panel(app, false);
    app.task_board.work_sidebar_opening_task = None;
    let close_detail = close_task_detail(app);
    app.task_board.switch_work_view(BuiltinWorkView::AllTasks);
    let open = if same_board {
        iced::Task::none()
    } else if same_project {
        open_tab(app, path.to_owned())
    } else {
        switch_board_project(app, path)
    };
    if let Some(tab) = tab {
        let project = app.task_board.work_project.get_or_insert_with(WorkProjectView::default);
        project.tab = tab;
        app.task_board.work_sidebar_projects.entry(path.to_owned()).or_default();
    } else {
        app.task_board.work_project = None;
    }
    iced::Task::batch([close_detail, close_employees, open, work_project_activity::refresh_preview(app)])
}

fn work_project_unavailable(app: &mut App) -> iced::Task<Message> {
    app.show_localized_toast(
        crate::app::state::ToastKind::Error,
        "项目目录不存在或不可访问",
        vec![],
    )
}

pub(crate) fn activate_tab(app: &mut App, project_changed: bool) -> iced::Task<Message> {
    let Some(path) = app.resource_tabs.boards.project(&app.navigation_tabs).clone() else {
        return iced::Task::none();
    };
    if project_changed {
        app.workflow_manager.close_project_drawer();
        if let Some(project) = &mut app.task_board.work_project {
            project.properties = Default::default();
            project.progress = Default::default();
            project.activity = Default::default();
        }
        app.task_board.task_board_settings =
            desktop_workspace::projects::project_board_settings(
                &app.workspace_state.recent_projects_meta,
                &path,
            );
    }
    app.task_board.task_board_loading = true;
    let preferences = super::work_view_prefs::update(app, &TaskBoardMessage::LoadTasks)
        .unwrap_or_else(iced::Task::none);
    let project_previews = sidebar_projects::activate(app, &path);
    let work_projects = work_projects::refresh(app);
    #[cfg(not(target_arch = "wasm32"))]
    let quick_actions = crate::app::views::task_board::modals::quick_actions::load_sidebar(app);
    iced::Task::batch([
        preferences,
        execution_update::refresh_dispatch_config(app, None),
        project_previews,
        maybe_schedule_worktree_snapshot_refresh(app, true),
        sync_task_board_gateway_snapshot(path),
        work_projects,
        work_project_properties::load(app),
        work_project_activity::load(app, false),
        #[cfg(not(target_arch = "wasm32"))]
        quick_actions,
    ])
}

pub(crate) fn close_tab(app: &mut App) {
    app.workflow_manager.close_project_drawer();
    if app.task_board.work_detail_inline {
        let _ = close_task_detail(app);
    }
    app.task_board.form_prompt = Default::default();
    app.task_board.work_project = None;
    app.task_board.clear_work_project_snapshots();
    app.task_board.work_log = None;
    app.task_board.work_sidebar_projects.clear();
    app.task_board.work_sidebar_opening_task = None;
    app.task_board.work_search = None;
    app.task_board.work_toolbar_menu = None;
    app.task_board.work_table_columns_menu = None;
    app.task_board.task_table_hovered_row = None;
    super::advanced_filter::discard(&mut app.task_board);
    app.task_board.work_sidebar_menu = None;
    app.task_board.work_sidebar_views_hovered = false;
    app.task_board.work_sidebar_hovered_view = None;
    app.task_board.scheduled_tasks_refresh = None;
    app.task_board.list_bulk_pending = None;
    app.task_board.close_list_bulk_picker();
    #[cfg(not(target_arch = "wasm32"))]
    {
        use crate::app::project_order::ProjectList;

        app.task_quick_actions.board.close();
        app.workbench_projects.close_menu(ProjectList::Page(Screen::TaskBoard));
        app.workbench_projects.close_menu(ProjectList::TaskBoardPicker);
    }
    taskboard::update::local::close_board(
        &mut app.task_board.task_board_worktree_snapshot_loading,
        &mut app.task_board.task_board_bulk_active_status,
        &mut app.task_board.task_board_selected_tasks,
    );
}

fn task_board_project_matches(app: &crate::app::App, project_path: &str) -> bool {
    taskboard::update::projection::task_board_project_matches(
        app.resource_tabs.boards.project(&app.navigation_tabs).as_deref(),
        project_path,
    )
}

fn prepare_table_row_action(app: &mut App, task_id: &str) -> bool {
    if app.task_board.work_display_mode() != taskboard::work_views::TaskBoardViewMode::Table
        || !list_bulk_editor::editor_ready(app)
        || app.navigation_panels.show_system_settings
        || app.task_board.task_board_create_modal_open
        || app.task_board.task_board_settings_modal_open
        || !list_bulk::is_visible_selectable_task(app, task_id)
    {
        return false;
    }
    app.task_board.task_board_context_menu = None;
    app.task_board.task_table_hovered_row = None;
    app.task_board.close_list_bulk_picker();
    true
}

pub(crate) fn accepts_task_mode_selection(app: &App) -> bool {
    let Some(runtime) = app.current_session_runtime_ref() else { return true };
    let board = app.resource_tabs.boards.workspace(&app.task_board);
    board_accepts_native_selection(
        &board.task_board_settings, initial_task_status_for_app(app),
        runtime.task_picker.scope.as_ref().map(|s| s.agent.as_str()),
        runtime.task_picker.native.acp_native_selection(),
    )
}

fn initial_task_status_for_app(app: &crate::app::App) -> TaskStatus {
    app.resource_tabs.boards.workspace(&app.task_board).task_board_settings.workflow()
        .and_then(|workflow| workflow.statuses.into_iter().find(|status| status.enabled))
        .map_or(TaskStatus::Pool, |status| status.status)
}

fn sync_agent_scheduler_status_for_current_project(
    app: &crate::app::App,
) -> iced::Task<crate::app::Message> {
    app.resource_tabs.boards.project(&app.navigation_tabs)
        .clone()
        .map(sync_agent_scheduler_status)
        .unwrap_or_else(iced::Task::none)
}

fn agent_scheduler_gateway_unavailable(error: &str) -> bool {
    gateway_http::is_gateway_unavailable_error(error)
}

fn apply_agent_scheduler_status(
    app: &mut crate::app::App,
    response: vw_api_agent_scheduler::AgentSchedulerTaskBoardStatusResponse,
) -> Vec<Task> {
    let updated = projection_state(app).status(response);
    let board = &mut app.task_board;
    if let Some(task) = &board.task_board_viewing_logs {
        board.detail.prompt_markdown.update(&task.prompt);
        if task.archived || task.deleted {
            board.detail.prompt_draft = None;
        }
    }
    updated
}
fn apply_agent_scheduler_logs(
    app: &mut crate::app::App,
    responses: Vec<vw_api_agent_scheduler::AgentSchedulerTaskLogsResponse>,
) -> Vec<Task> {
    projection_state(app).log_responses(responses)
}

fn schedule_agent_scheduler_status_followup_ticks(
    app: &mut crate::app::App,
    updated_tasks: &[Task],
) -> iced::Task<crate::app::Message> {
    if taskboard::update::projection::should_schedule_merge(
        &app.task_board.task_board_settings,
        updated_tasks,
        app.task_board.scheduler_dispatch_enabled == Some(true),
    ) {
        schedule_auto_merge_tick_with_deadline(app)
    } else {
        iced::Task::none()
    }
}

fn refresh_when_schedule_is_due(app: &mut App, project_path: &str) -> iced::Task<Message> {
    let board = &mut app.task_board;
    let due = board.task_board_tasks.iter().filter(|task| !task.archived && !task.deleted).filter_map(|task| {
        let timestamp = task.scheduled_at.as_deref()?;
        let date = chrono::DateTime::parse_from_rfc3339(timestamp).ok()?;
        u64::try_from(date.timestamp_millis()).ok()
    }).min();
    let Some(due) = due else {
        board.scheduled_tasks_refresh = None;
        return iced::Task::none();
    };
    let now = runtime_time::now_ms();
    let refresh_at_ms = due.saturating_add(6_000).clamp(now + 6_000, now + 86_400_000);
    if board.scheduled_tasks_refresh.as_ref().is_some_and(|(project, pending)| {
        project == project_path && *pending <= refresh_at_ms
    }) {
        return iced::Task::none();
    }
    board.scheduled_tasks_refresh = Some((project_path.to_owned(), refresh_at_ms));
    crate::app::message::after(
        std::time::Duration::from_millis(refresh_at_ms - now),
        TaskBoardMessage::ScheduledTasksRefresh { project_path: project_path.to_owned(), refresh_at_ms }.into(),
    )
}

pub fn update(
    app: &mut crate::app::App,
    message: TaskBoardMessage,
) -> iced::Task<crate::app::Message> {
    use taskboard::{creation, message::AdvancedWorkFilterAction, work_log::Event as WorkLogEvent};

    // The chat composer always creates tasks for its own workspace.
    if app.resource_tabs.boards.mounted().is_some()
        && matches!(&message, TaskBoardMessage::AddTaskFromInput(_)
            | TaskBoardMessage::AddTaskFromInputWithOptions { .. }
            | TaskBoardMessage::TaskModePicker(_))
    {
        use crate::app::resource_tabs::board::runtime;
        runtime::leave(app);
        let task = update(app, message);
        let task = runtime::scope(app, task);
        runtime::sync(app);
        return task;
    }

    let message = match message {
        TaskBoardMessage::EditNative(..) | TaskBoardMessage::EditNativeLoaded(..)
        | TaskBoardMessage::ApplyNativeToSelected(_) => return native_edit::update(app, message),
        TaskBoardMessage::TaskModePicker(event) => return crate::app::message::chat::input::task_mode::update_picker(app, event),
        TaskBoardMessage::ExecutionSessions(event) => return execution_sessions::update(app, event),
        TaskBoardMessage::LoadWorkProjectActivity { append } => {
            return work_project_activity::load(app, append);
        }
        TaskBoardMessage::WorkProjectActivityLoaded { project_path, generation, append, result } => {
            work_project_activity::loaded(app, &project_path, generation, append, result);
            return iced::Task::none();
        }
        TaskBoardMessage::WorkProjectProgressLoaded { project_path, generation, result } => {
            return work_project_progress::loaded(app, &project_path, generation, result);
        }
        TaskBoardMessage::LoadWorkProjectProperties => return work_project_properties::load(app),
        TaskBoardMessage::WorkProjectPropertiesLoaded { generation, result } => {
            return work_project_properties::loaded(app, generation, result);
        }
        TaskBoardMessage::WorkProjectMemberLoaded(generation, member) => {
            work_project_properties::member_loaded(app, generation, member);
            return iced::Task::none();
        }
        TaskBoardMessage::WorkProjectAccess(event) => return project_access::update(app, event),
        TaskBoardMessage::EditWorkProjectProperty(editor) => {
            return work_project_properties::edit(app, editor);
        }
        TaskBoardMessage::SearchWorkProjectLead(query) => {
            work_project_properties::search(app, query);
            return iced::Task::none();
        }
        TaskBoardMessage::ShiftWorkProjectCalendar(offset) => {
            work_project_properties::shift_calendar(app, offset);
            return iced::Task::none();
        }
        TaskBoardMessage::SaveWorkProjectProperty(change) => {
            return work_project_properties::save(app, change);
        }
        TaskBoardMessage::SelectWorkDetailedTask { project_path, task_id } => {
            let board = &app.task_board;
            if !detailed_view_active(app)
                || board.task_board_create_modal_open
                || board.task_board_settings_modal_open
                || board.task_board_viewing_logs.is_some() && !board.work_detail_inline
                || app.navigation_panels.show_system_settings
            {
                return iced::Task::none();
            }
            let local = task_board_project_matches(app, &project_path);
            if local && board.work_detail_inline && board.detail.task_id == task_id {
                return super::work_view_prefs::record_task_view(app, &task_id);
            }
            if detail_mutation_pending(app)
                || !crate::app::views::task_board::detailed_task_visible(app, &project_path, &task_id)
            {
                return iced::Task::none();
            }
            if local {
                return open_detailed_task(app, project_path, task_id, false);
            }
            if all_tasks_detailed(app) {
                return work_projects::open_detailed_task(app, project_path, task_id);
            }
            return sidebar_projects::open_task(app, project_path, task_id);
        }
        TaskBoardMessage::ResizeWorkDetailed(event) => {
            app.task_board.work_detailed_layout.resize(event.split, event.ratio);
            return iced::Task::none();
        }
        message => message,
    };
    let reconcile = matches!(
        &message,
        TaskBoardMessage::AgentSchedulerStatusLoaded { .. }
            | TaskBoardMessage::TasksLoaded { .. }
            | TaskBoardMessage::TaskCreated { .. }
            | TaskBoardMessage::SelectWorkDisplayMode(_)
            | TaskBoardMessage::ChangeWorkDisplay(_)
            | TaskBoardMessage::SelectWorkView(_)
            | TaskBoardMessage::SelectWorkProjectTab(_)
            | TaskBoardMessage::OpenWorkProjectTasks(_)
            | TaskBoardMessage::OpenSavedWorkView(_)
            | TaskBoardMessage::DuplicateWorkView
            | TaskBoardMessage::DeleteWorkView
            | TaskBoardMessage::SaveWorkFilterAsView
            | TaskBoardMessage::CreateWorkView
            | TaskBoardMessage::ApplyQuickWorkFilter
            | TaskBoardMessage::ApplyWorkFilterCalendar
            | TaskBoardMessage::AdvancedWorkFilter(
                AdvancedWorkFilterAction::Apply | AdvancedWorkFilterAction::SwitchToSimple
            )
            | TaskBoardMessage::RemoveWorkFilter(_)
            | TaskBoardMessage::ClearWorkFilter
            | TaskBoardMessage::TogglePinnedTask(_)
            | TaskBoardMessage::TogglePersonalTask(_)
            | TaskBoardMessage::CloseTaskLogs
            | TaskBoardMessage::CloseTaskPanel
            | TaskBoardMessage::CreateTaskCancelled
            | TaskBoardMessage::Creation(creation::Event::Submitted { .. })
            | TaskBoardMessage::CloseSettingsModal
            | TaskBoardMessage::ToggleWorktreePixelOffice(_)
            | TaskBoardMessage::WorkLog(WorkLogEvent::Close | WorkLogEvent::Toggle)
    );
    let completing_detail_mutation = matches!(&message, TaskBoardMessage::Detail(_))
        && app.task_board.work_detail_inline
        && detail_mutation_pending(app);
    let preserve_archived_detail = matches!(
        &message,
        TaskBoardMessage::AgentSchedulerStatusLoaded { .. }
            | TaskBoardMessage::TasksLoaded { .. }
            | TaskBoardMessage::Detail(taskboard::detail::Event::TaskFlagSaved { .. })
    );
    let dispatch_tick = if matches!(&message, TaskBoardMessage::UiTick) {
        execution_update::dispatch_tick(app)
    } else {
        iced::Task::none()
    };
    let task = iced::Task::batch([
        dispatch_tick,
        update_with_parent(app, message, None, DetailPresentation::Page),
    ]);
    if reconcile || completing_detail_mutation && !detail_mutation_pending(app) {
        return iced::Task::batch([
            task,
            reconcile_detailed_selection(app, preserve_archived_detail),
        ]);
    }
    task
}

#[derive(Clone, Copy)]
enum DetailPresentation {
    Page,
    Inline { automatic: bool },
}

fn close_task_detail(app: &mut App) -> iced::Task<Message> {
    if app.task_board.task_board_viewing_logs.is_some() {
        return update_with_parent(
            app,
            TaskBoardMessage::CloseTaskLogs,
            None,
            DetailPresentation::Page,
        );
    }
    iced::Task::none()
}

fn prepare_work_panel(app: &mut App) -> iced::Task<Message> {
    let close_detail = close_task_detail(app);
    let board = &mut app.task_board;
    board.work_sidebar_opening_task = None;
    board.work_search = None;
    board.work_toolbar_menu = None;
    board.work_sidebar_menu = None;
    board.work_table_columns_menu = None;
    board.task_board_context_menu = None;
    board.task_board_drag_pending = None;
    board.task_board_dragging = None;
    board.close_list_bulk_picker();
    super::advanced_filter::discard(board);
    close_detail
}

fn set_employee_panel(app: &mut App, open: bool) -> iced::Task<Message> {
    if app.task_board.task_board_worktree_pixel_office == open {
        return iced::Task::none();
    }
    app.task_board.task_board_worktree_pixel_office = open;
    app.save_desktop_preference("task_board_worktree_pixel_office", open.into())
}

fn toggle_employee_panel(app: &mut App, open: bool) -> iced::Task<Message> {
    if !open {
        return set_employee_panel(app, false);
    }
    let board = &app.task_board;
    let detail_pending = if board.work_detail_inline {
        detail_mutation_pending(app)
    } else {
        board.detail.write_pending()
    };
    if app.resource_tabs.boards.project(&app.navigation_tabs).is_none()
        || board.task_board_create_modal_open
        || board.task_board_settings_modal_open
        || detail_pending
        || board.work_log.as_ref().is_some_and(|state| state.has_dialog())
    {
        return iced::Task::none();
    }
    let prepare = prepare_work_panel(app);
    app.task_board.work_log = None;
    let show = set_employee_panel(app, true);
    let refresh = maybe_schedule_worktree_snapshot_refresh(app, true);
    iced::Task::batch([prepare, show, refresh])
}

fn open_detailed_task(
    app: &mut App,
    project_path: String,
    task_id: String,
    automatic: bool,
) -> iced::Task<Message> {
    update_with_parent(
        app,
        TaskBoardMessage::OpenTaskDetail { project_path, task_id },
        None,
        DetailPresentation::Inline { automatic },
    )
}

fn detailed_view_active(app: &App) -> bool {
    let board = &app.task_board;
    app.task_board_active()
        && board.work_display_mode() == TaskBoardViewMode::Detailed
        && board
            .work_project
            .as_ref()
            .is_none_or(|project| project.tab == WorkProjectTab::Tasks)
        && board.work_log.is_none()
        && !board.task_board_worktree_pixel_office
}

fn all_tasks_detailed(app: &App) -> bool {
    let board = &app.task_board;
    board.work_project.is_none()
        && board.work_view == BuiltinWorkView::AllTasks
        && board.selected_work_view.is_none()
        && detailed_view_active(app)
}

fn detail_mutation_pending(app: &App) -> bool {
    use taskboard::detail::Operation;

    app.task_board.detail.request.is_some_and(|(_, operation)| {
        !matches!(operation, Operation::Load | Operation::PollReplies | Operation::RefreshActivity)
    })
}

fn reconcile_detailed_selection(
    app: &mut App,
    preserve_archived_detail: bool,
) -> iced::Task<Message> {
    let board = &app.task_board;
    if !app.task_board_active() {
        return iced::Task::none();
    }
    if !detailed_view_active(app) {
        return if board.work_detail_inline {
            close_task_detail(app)
        } else {
            iced::Task::none()
        };
    }
    if board.task_board_loading
        || board.task_board_create_modal_open
        || board.task_board_settings_modal_open
        || board.work_sidebar_opening_task.is_some()
        || board.task_board_viewing_logs.is_some() && !board.work_detail_inline
        || detail_mutation_pending(app)
    {
        return iced::Task::none();
    }
    let Some(project_path) = app.resource_tabs.boards.project(&app.navigation_tabs).as_ref() else {
        return iced::Task::none();
    };
    if preserve_archived_detail
        && board.work_detail_inline
        && board.task_board_viewing_logs.as_ref().is_some_and(|task| task.archived && !task.deleted)
    {
        return iced::Task::none();
    }
    let tasks = crate::app::views::task_board::detailed_tasks(app);
    if board.work_detail_inline && tasks.iter().any(|task| task.id == board.detail.task_id) {
        return iced::Task::none();
    }
    let Some(first) = tasks.first() else {
        return close_task_detail(app);
    };
    open_detailed_task(app, project_path.clone(), first.id.clone(), true)
}

fn update_with_parent(
    app: &mut App,
    message: TaskBoardMessage,
    subtask_parent: Option<String>,
    presentation: DetailPresentation,
) -> iced::Task<Message> {
    let message = match message {
        TaskBoardMessage::HoverTaskTableRow { task_id, hovered } => {
            use taskboard::work_views::TaskBoardViewMode;
            let active = app.task_board_active();
            let board = &mut app.task_board;
            if hovered {
                if active
                    && matches!(
                        board.work_display_mode(),
                        TaskBoardViewMode::List | TaskBoardViewMode::Table
                    )
                {
                    board.task_table_hovered_row = Some(task_id);
                }
            } else if board.task_table_hovered_row.as_ref() == Some(&task_id) {
                board.task_table_hovered_row = None;
            }
            return iced::Task::none();
        }
        message => message,
    };
    if let Some(task) = list_bulk_editor::update(app, &message) {
        return task;
    }
    let message = match list_bulk::update(app, message) {
        Ok(action) => return action,
        Err(message) => message,
    };
    let message = match message {
        TaskBoardMessage::Detail(event) => return detail_update::update(app, event),
        TaskBoardMessage::FormPrompt(event) => return form_prompt::update(app, event),
        TaskBoardMessage::Creation(event) => return creation::update(app, event),
        TaskBoardMessage::WorkLog(event) => return work_log::update(app, event),
        TaskBoardMessage::ToggleWorktreePixelOffice(open) => return toggle_employee_panel(app, open),
        TaskBoardMessage::GanttSyncScroll { .. } | TaskBoardMessage::GanttHorizontalScrolled { .. } => {
            use iced::widget::operation::{AbsoluteOffset, scroll_to};
            use taskboard::board::{gantt_body_scroll_id, gantt_header_scroll_id};
            let (x, project_path, sync_body) = match message {
                TaskBoardMessage::GanttSyncScroll { x, project_path } => (x, project_path, true),
                TaskBoardMessage::GanttHorizontalScrolled { x, project_path } => (x, project_path, false),
                _ => unreachable!(),
            };
            if app.task_board.work_display_mode() != taskboard::work_views::TaskBoardViewMode::Gantt
                || !x.is_finite()
            {
                return iced::Task::none();
            }
            let offset = AbsoluteOffset { x: Some(x.max(0.0)), y: None };
            let header = scroll_to(gantt_header_scroll_id(project_path.as_deref()), offset);
            return if sync_body {
                iced::Task::batch([header, scroll_to(gantt_body_scroll_id(project_path.as_deref()), offset)])
            } else {
                header
            };
        }
        TaskBoardMessage::CreateTaskInProject(path) => {
            if app.task_board.task_board_create_modal_open
                || (app.resource_tabs.boards.project(&app.navigation_tabs).as_ref() != Some(&path)
                    && !app.workspace_state.recent_projects.contains(&path))
            {
                return iced::Task::none();
            }
            let open = update(app, TaskBoardMessage::CreateTask);
            let select = creation::update(app, taskboard::creation::Event::PickProject(path));
            return iced::Task::batch([open, select]);
        }
        TaskBoardMessage::CreateTaskChild(parent) => {
            if prepare_table_row_action(app, &parent) {
                return update_with_parent(app, TaskBoardMessage::CreateTask, Some(parent), DetailPresentation::Page);
            }
            return iced::Task::none();
        }
        TaskBoardMessage::RenameTask(task_id) => {
            if prepare_table_row_action(app, &task_id) {
                let open = update(app, TaskBoardMessage::EditTask(task_id));
                let rename = detail_update::update(
                    app,
                    taskboard::detail::Event::EditField(Some(Field::Title)),
                );
                return iced::Task::batch([open, rename]);
            }
            return iced::Task::none();
        }
        TaskBoardMessage::ToggleSidebarProject(path) => return sidebar_projects::toggle(app, path),
        TaskBoardMessage::ReloadSidebarProjectTasks(path) => {
            return sidebar_projects::refresh(app, path);
        }
        TaskBoardMessage::LoadMoreSidebarProjectTasks(path) => {
            if let Some(project) = app.task_board.work_sidebar_projects.get_mut(&path) {
                project.limit = project.limit.saturating_add(taskboard::work_views::SIDEBAR_TASK_PAGE_SIZE);
            }
            return iced::Task::none();
        }
        TaskBoardMessage::SidebarProjectTasksLoaded { project_path, generation, result } => {
            sidebar_projects::loaded(app, &project_path, generation, result);
            return iced::Task::none();
        }
        TaskBoardMessage::WorkProjectSnapshotsLoaded { generation, result } => {
            work_projects::loaded(app, generation, result);
            return iced::Task::none();
        }
        TaskBoardMessage::OpenSidebarProjectTask { project_path, task_id } => {
            if all_tasks_detailed(app)
                && (app.task_board.task_board_viewing_logs.is_none() || app.task_board.work_detail_inline)
                && crate::app::views::task_board::detailed_task_visible(app, &project_path, &task_id)
            {
                return update(app, TaskBoardMessage::SelectWorkDetailedTask { project_path, task_id });
            }
            return sidebar_projects::open_task(app, project_path, task_id);
        }
        TaskBoardMessage::CreateTaskSubmitted => {
            if app.task_board.task_board_is_import_mode {
                return iced::Task::none();
            }
            return creation::submit(app, false);
        }
        TaskBoardMessage::ImportProgress { generation, created, total } => {
            if app.task_board.import.pending == Some(generation) {
                let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
                app.task_board.import.feedback = Some(Ok(i18n.sprintf(
                    "已导入 %u / %u 项", &[created.into(), total.into()],
                )));
            }
            return iced::Task::none();
        }
        TaskBoardMessage::ImportFinished { generation, project, created, error, retry } => {
            return import::finish(app, generation, project, created, error, retry);
        }
        TaskBoardMessage::ToggleImportMode(_) | TaskBoardMessage::CreateTaskCancelled
        | TaskBoardMessage::CloseTaskPanel if app.task_board.import.pending.is_some() => {
            return iced::Task::none();
        }
        message @ (TaskBoardMessage::ImportExample(_) | TaskBoardMessage::ImportEditorAction(_)
            | TaskBoardMessage::ClearImportEditor | TaskBoardMessage::ImportFileLoaded(_)
            | TaskBoardMessage::ReloadImportCatalog
            | TaskBoardMessage::ValidateImport | TaskBoardMessage::ImportTasksSubmitted) => {
            return import::update(app, message);
        }
        TaskBoardMessage::CreateTaskCancelled if app.task_board.create.submitting
            || app.task_board.create.editing_handoff => {
            return iced::Task::none();
        }
        TaskBoardMessage::ToggleImportMode(true) if app.task_board.create.creating_subtask
            || app.task_board.create.submitting =>
        {
            return iced::Task::none();
        }
        message @ TaskBoardMessage::ToggleImportMode(true) => {
            app.task_board.create.ai = None;
            app.task_board.create.error = None;
            message
        }
        TaskBoardMessage::UpdateDraftDescription(_)
            if app.task_board.task_board_create_modal_open
                && (app.task_board.create.submitting
                    || app.task_board.create.ai.as_ref().is_some_and(|ai| {
                        ai.model.open || ai.generation.is_some() || ai.preview.is_some()
                    })) =>
        {
            return iced::Task::none();
        }
        TaskBoardMessage::AdvancedWorkFilter(action) => {
            return super::advanced_filter::update(app, action);
        }
        TaskBoardMessage::SetWorkSidebarVisible(visible) => {
            let board = &mut app.task_board;
            board.work_sidebar_visible = Some(visible);
            if !visible {
                board.work_sidebar_menu = None;
                board.work_sidebar_views_hovered = false;
                board.work_sidebar_hovered_view = None;
                #[cfg(not(target_arch = "wasm32"))]
                app.workbench_projects
                    .close_menu(crate::app::project_order::ProjectList::Page(Screen::TaskBoard));
            }
            return iced::Task::none();
        }
        TaskBoardMessage::HoverWorkSidebarViews(hovered) => {
            app.task_board.work_sidebar_views_hovered = hovered;
            return iced::Task::none();
        }
        TaskBoardMessage::HoverWorkSidebarView(view, hovered) => {
            let current = &mut app.task_board.work_sidebar_hovered_view;
            if hovered {
                *current = Some(view);
            } else if current.as_ref() == Some(&view) {
                *current = None;
            }
            return iced::Task::none();
        }
        TaskBoardMessage::ToggleWorkSidebarView(view) => {
            let board = &mut app.task_board;
            let expanded = !board.work_sidebar_view_expanded(&view);
            board.work_sidebar_view_expansion.insert(view, expanded);
            return iced::Task::none();
        }
        TaskBoardMessage::SearchWorkFilter(query) => {
            app.task_board.work_filter_query = query;
            return iced::Task::none();
        }
        TaskBoardMessage::PickWorkReleaseStatus(field, status) => {
            match field {
                desktop_task_model::TaskVersionField::Affected => app.task_board.work_affected_version_status = status,
                desktop_task_model::TaskVersionField::Release => app.task_board.work_release_status = status,
            }
            return iced::Task::none();
        }
        TaskBoardMessage::SearchWorkFilterValue(query) => {
            app.task_board.work_filter_value_query = query;
            return iced::Task::none();
        }
        TaskBoardMessage::SelectWorkFilterField(field) => {
            if app.task_board.work_toolbar_menu == Some(taskboard::work_views::WorkToolbarMenu::Filter)
                && app.task_board.work_filter_field.as_ref() != Some(&field)
            {
                let query = crate::app::views::task_board::inherited_filter_query(app, &field);
                let board = &mut app.task_board;
                if field == taskboard::work_views::WorkFilterField::AffectedVersion {
                    board.work_affected_version_status = desktop_task_model::TaskVersionField::Affected.initial_status();
                }
                board.work_filter_field = Some(field);
                board.work_filter_value_query = query;
                board.work_release_status = Default::default();
                board.work_date_calendar = None;
            }
            return iced::Task::none();
        }
        TaskBoardMessage::DismissWorkFilterField(field) => {
            let board = &mut app.task_board;
            if board.work_filter_field.as_ref() == Some(&field) {
                board.work_filter_field = None;
                board.work_filter_value_query.clear();
                board.work_release_status = Default::default();
                board.work_date_calendar = None;
            }
            return iced::Task::none();
        }
        message => message,
    };
    if matches!(&message, TaskBoardMessage::CreateTask) {
        if app.task_board.task_board_create_modal_open {
            return iced::Task::none();
        }
        app.task_board.work_sidebar_opening_task = None;
        let board = &mut app.task_board;
        board.import.clear_project_values(&mut board.task_board_import_editor);
        app.task_board.create = Default::default();
        app.task_board.form_prompt = Default::default();
        app.task_board.task_board_is_import_mode = false;
        app.task_board.work_search = None;
    }
    if matches!(&message, TaskBoardMessage::CreateTaskCancelled) {
        app.task_board.create = Default::default();
    } else if matches!(&message, TaskBoardMessage::CloseTaskPanel) {
        app.task_board.create.ai = None;
    }
    if matches!(
        &message,
        TaskBoardMessage::CreateTaskCancelled
            | TaskBoardMessage::ToggleImportMode(_)
            | TaskBoardMessage::CloseTaskPanel
    ) || !app.task_board.task_board_create_modal_open
        && matches!(&message, TaskBoardMessage::SelectDetailTab(_))
    {
        app.task_board.form_prompt = Default::default();
    }
    let opens_detail_page = matches!(presentation, DetailPresentation::Page)
        && matches!(&message, TaskBoardMessage::OpenTaskDetail { .. });
    if opens_detail_page || matches!(
        &message,
        TaskBoardMessage::CreateTask
            | TaskBoardMessage::OpenSettingsModal
            | TaskBoardMessage::EditTask(_)
            | TaskBoardMessage::CloseBoard
    ) {
        app.task_board.work_toolbar_menu = None;
        app.task_board.work_table_columns_menu = None;
        super::advanced_filter::discard(&mut app.task_board);
    }
    if opens_detail_page || matches!(
        &message,
        TaskBoardMessage::SetSidebarWorkViewVisible(..)
            | TaskBoardMessage::ContextMenuOpened { .. }
            | TaskBoardMessage::ContextMenuClosed
            | TaskBoardMessage::TaskDeleted(_)
            | TaskBoardMessage::TaskArchived(_)
            | TaskBoardMessage::DuplicateTask(_)
            | TaskBoardMessage::ExecuteTask { .. }
    ) {
        app.task_board.work_sidebar_menu = None;
        app.task_board.work_table_columns_menu = None;
    }
    if app.task_board.list_cell_picker.is_some()
        && (opens_detail_page || matches!(&message, TaskBoardMessage::ContextMenuOpened { .. }))
    {
        app.task_board.close_list_bulk_picker();
    }
    if opens_detail_page {
        app.task_board.work_sidebar_opening_task = None;
        app.task_board.work_search = None;
    }
    if app.task_board.task_board_viewing_logs.is_some()
        && (matches!(
            &message,
            TaskBoardMessage::SelectWorkView(_)
                | TaskBoardMessage::OpenSavedWorkView(_)
                | TaskBoardMessage::CreateWorkView
        ) || subtask_parent.is_none() && matches!(&message, TaskBoardMessage::CreateTask))
    {
        let close = close_task_detail(app);
        let navigate = update_with_parent(app, message, subtask_parent, presentation);
        return iced::Task::batch([close, navigate]);
    }
    let returning_to_work_views = matches!(
        &message,
        TaskBoardMessage::SelectWorkView(_)
            | TaskBoardMessage::OpenSavedWorkView(_)
            | TaskBoardMessage::CreateWorkView
    );
    let mut refresh_work_projects = iced::Task::none();
    let mut close_employees = iced::Task::none();
    if returning_to_work_views {
        app.task_board.work_log = None;
        close_employees = set_employee_panel(app, false);
        app.task_board.work_sidebar_opening_task = None;
        if app.task_board.work_project.take().is_some() {
            app.workflow_manager.close_project_drawer();
            app.task_board.work_toolbar_menu = None;
            super::advanced_filter::discard(&mut app.task_board);
            if !matches!(&message, TaskBoardMessage::SelectWorkView(BuiltinWorkView::AllTasks)) {
                refresh_work_projects = work_projects::refresh(app);
            }
        }
    }
    if let Some(task) = super::work_view_prefs::update(app, &message) {
        return iced::Task::batch([task, close_employees, refresh_work_projects]);
    }
    match &message {
        TaskBoardMessage::ShowWorkToolbarMenu(menu) => {
            #[cfg(not(target_arch = "wasm32"))]
            if *menu != Some(taskboard::work_views::WorkToolbarMenu::Projects) {
                app.workbench_projects.close_menu(crate::app::project_order::ProjectList::TaskBoardPicker);
            }
            let board = &mut app.task_board;
            board.work_toolbar_menu = *menu;
            board.work_table_columns_menu = None;
            super::advanced_filter::discard(board);
            if menu.is_some() {
                board.task_board_context_menu = None;
                board.work_sidebar_menu = None;
                board.close_list_bulk_picker();
            }
            if *menu == Some(taskboard::work_views::WorkToolbarMenu::Filter) {
                let applied = board.work_filter.clone();
                super::work_view_prefs::load_filter_draft(board, &applied);
                board.work_filter_field = None;
                board.work_filter_query.clear();
                board.work_filter_value_query.clear();
                board.work_release_status = Default::default();
                return iced::widget::operation::focus(
                    crate::app::views::task_board::WORK_FILTER_SEARCH_INPUT_ID,
                );
            }
            return iced::Task::none();
        }
        TaskBoardMessage::ShowWorkSidebarMenu(menu) => {
            app.task_board.work_sidebar_menu.clone_from(menu);
            if menu.is_some() {
                app.task_board.task_board_context_menu = None;
                app.task_board.work_toolbar_menu = None;
                app.task_board.work_table_columns_menu = None;
            }
            return iced::Task::none();
        }
        TaskBoardMessage::LoadMoreSidebarWorkTasks(view) => {
            use taskboard::work_views::SIDEBAR_TASK_PAGE_SIZE;
            let limit = app.task_board.work_sidebar_task_limits
                .entry(view.clone())
                .or_insert(SIDEBAR_TASK_PAGE_SIZE);
            *limit = limit.saturating_add(SIDEBAR_TASK_PAGE_SIZE);
            return iced::Task::none();
        }
        TaskBoardMessage::SelectWorkDisplayMode(mode) => {
            let board = &mut app.task_board;
            if board.work_toolbar_menu != Some(taskboard::work_views::WorkToolbarMenu::Display) {
                board.work_toolbar_menu = None;
            }
            let current = board.work_display_mode_mut();
            if *current != *mode {
                *current = *mode;
                board.work_table_columns_menu = None;
                board.task_table_hovered_row = None;
                board.task_board_selected_tasks.clear();
                board.close_list_bulk_picker();
                board.task_board_bulk_active_status = None;
                board.task_board_drag_pending = None;
                board.task_board_dragging = None;
                board.task_board_context_menu = None;
                return super::work_view_prefs::save_work_display(app);
            }
            return iced::Task::none();
        }
        TaskBoardMessage::ShowWorkTableColumns(anchor) => {
            use taskboard::work_views::{TaskBoardViewMode, WorkTableColumnsAnchor, WorkToolbarMenu};
            let board = &mut app.task_board;
            let anchor = anchor.as_ref().filter(|anchor| {
                board.work_display_mode() == TaskBoardViewMode::Table
                    && match anchor {
                        WorkTableColumnsAnchor::Options => {
                            board.work_toolbar_menu == Some(WorkToolbarMenu::Display)
                        }
                        WorkTableColumnsAnchor::Header(_) => true,
                    }
            });
            board.work_table_columns_menu = anchor.cloned().map(|anchor| (anchor, String::new()));
            if let Some(anchor) = anchor {
                if matches!(anchor, WorkTableColumnsAnchor::Header(_)) {
                    board.work_toolbar_menu = None;
                    super::advanced_filter::discard(board);
                }
                board.task_board_context_menu = None;
                board.work_sidebar_menu = None;
                board.close_list_bulk_picker();
                return iced::widget::operation::focus(
                    crate::app::views::task_board::WORK_TABLE_COLUMNS_SEARCH_ID,
                );
            }
            return iced::Task::none();
        }
        TaskBoardMessage::SearchWorkTableColumns(value) => {
            if let Some((_, query)) = &mut app.task_board.work_table_columns_menu {
                query.clone_from(value);
            }
            return iced::Task::none();
        }
        TaskBoardMessage::ChangeWorkDisplay(display) => {
            let board = &mut app.task_board;
            let mode = board.work_display_mode();
            let current = board.work_display_profiles_mut().get_mut(mode);
            if *current == *display {
                return iced::Task::none();
            }
            let visibility_changed = current.show_subtasks != display.show_subtasks
                || current.hidden_statuses != display.hidden_statuses
                || current.kanban_grouping != display.kanban_grouping
                || current.gantt_show_completed != display.gantt_show_completed;
            *current = display.clone();
            board.task_board_drag_pending = None;
            board.task_board_dragging = None;
            if visibility_changed {
                board.task_board_selected_tasks.clear();
                board.task_table_hovered_row = None;
                board.close_list_bulk_picker();
                board.task_board_bulk_active_status = None;
                board.task_board_context_menu = None;
            }
            return super::work_view_prefs::save_work_display(app);
        }
        TaskBoardMessage::BackToProjectTasks => {
            let close = close_task_detail(app);
            let Some(path) = app.resource_tabs.boards.project(&app.navigation_tabs).as_ref() else {
                return close;
            };
            let board = &mut app.task_board;
            if board.work_project.is_none() {
                board.switch_work_view(BuiltinWorkView::AllTasks);
                board.work_sidebar_projects.entry(path.clone()).or_default();
                board.work_project = Some(WorkProjectView::default());
            }
            let select = update(app, TaskBoardMessage::SelectWorkProjectTab(WorkProjectTab::Tasks));
            return iced::Task::batch([close, select]);
        }
        TaskBoardMessage::SelectWorkProjectTab(tab) => {
            let board = &mut app.task_board;
            board.work_sidebar_opening_task = None;
            let mut changed = false;
            if let Some(project) = &mut board.work_project {
                changed = project.tab != *tab;
                project.tab = *tab;
                project.properties.editor = None;
                board.task_table_hovered_row = None;
                board.close_list_bulk_picker();
                board.work_toolbar_menu = None;
                board.work_table_columns_menu = None;
                board.work_sidebar_menu = None;
                board.task_board_context_menu = None;
                board.task_board_drag_pending = None;
                board.task_board_dragging = None;
                super::advanced_filter::discard(board);
            }
            return if changed { work_project_activity::load(app, false) } else { iced::Task::none() };
        }
        TaskBoardMessage::ToggleWorkProjectSidebar => {
            if let Some(project) = &mut app.task_board.work_project {
                project.sidebar_open = !project.sidebar_open;
                project.properties.editor = None;
            }
            return iced::Task::batch([
                work_project_properties::load(app),
                work_project_progress::load(app, true),
                work_project_activity::refresh_preview(app),
            ]);
        }
        TaskBoardMessage::ToggleWorkProjectSidebarSection(section) => {
            if let Some(project) = &mut app.task_board.work_project {
                if !project.collapsed_sidebar_sections.remove(section) {
                    project.collapsed_sidebar_sections.insert(*section);
                }
                if *section == taskboard::work_views::WorkProjectSidebarSection::Properties {
                    project.properties.editor = None;
                    if project.properties.snapshot.is_none() {
                        return work_project_properties::load(app);
                    }
                }
            }
            if *section == taskboard::work_views::WorkProjectSidebarSection::Progress {
                return work_project_progress::load(app, true);
            }
            if *section == taskboard::work_views::WorkProjectSidebarSection::Activity {
                return work_project_activity::refresh_preview(app);
            }
            return iced::Task::none();
        }
        TaskBoardMessage::ShowWorkProjectLabelBreakdown(by_label) => {
            if let Some(project) = &mut app.task_board.work_project {
                project.breakdown_by_label = *by_label;
            }
            return iced::Task::none();
        }
        TaskBoardMessage::SearchWorkTasks(query) => {
            let opening = app.task_board.work_search.is_none() && query.is_some();
            app.task_board.work_search.clone_from(query);
            if opening {
                app.task_board.work_toolbar_menu = None;
                app.task_board.work_sidebar_menu = None;
                return iced::widget::operation::focus(
                    crate::app::views::task_board::SEARCH_INPUT_ID,
                );
            }
            return iced::Task::none();
        }
        TaskBoardMessage::SelectDetailTab(tab) if *tab != TaskBoardDetailTab::Logs => {
            close_logs_context_menu(app);
            crate::app::subagents::execution::close(app);
        }
        TaskBoardMessage::ToggleWorkDisplayGroup(group) => {
            let groups = &mut app.task_board.collapsed_work_groups;
            if !groups.remove(group) {
                groups.insert(group.clone());
            }
            return iced::Task::none();
        }
        TaskBoardMessage::EditingTaskPropertyChanged { task_id, field_id, value } => {
            let board = &mut app.task_board;
            if board.task_property_save_in_progress.is_none()
                && board.task_board_editing_task_id.as_ref() == Some(task_id)
                && board.task_properties.iter().any(|field| &field.id == field_id && !field.archived)
            {
                board.task_board_draft.property_changes.insert(field_id.clone(), value.clone());
            }
            return iced::Task::none();
        }
        TaskBoardMessage::SaveEditingTaskProperty { task_id, field_id } => {
            return save_editing_task_property(app, task_id, field_id, None);
        }
        TaskBoardMessage::SelectWorkView(view) => {
            app.task_board.switch_work_view(*view);
            let refresh = if *view == BuiltinWorkView::AllTasks {
                iced::Task::done(TaskBoardMessage::LoadTasks.into())
            } else {
                refresh_work_projects
            };
            return iced::Task::batch([close_employees, refresh]);
        }
        #[cfg(not(target_arch = "wasm32"))]
        TaskBoardMessage::OpenFromHome => {
            return match home_project(app) {
                Some(path) => open_work_project(app, &path, None),
                None => app.show_localized_toast(
                    crate::app::state::ToastKind::Info,
                    "请先打开项目",
                    vec![],
                ),
            };
        }
        TaskBoardMessage::OpenWorkProject(path) => {
            return open_work_project(app, path, Some(WorkProjectTab::Overview));
        }
        TaskBoardMessage::OpenWorkProjectTasks(path) => {
            return open_work_project(app, path, Some(WorkProjectTab::Tasks));
        }
        TaskBoardMessage::SelectAllTasksInStatus(status) | TaskBoardMessage::InvertTaskSelectionInStatus(status) => {
            let path = app.resource_tabs.boards.project(&app.navigation_tabs).as_deref().unwrap_or("");
            let ids: Vec<_> = app.task_board.task_board_tasks.iter()
                .filter(|task| task.status == *status && app.task_board.work_task_visible(
                    path,
                    task,
                    crate::app::views::task_board::configured_work_agent(app, task),
                ))
                .map(|task| task.id.clone()).collect();
            for id in ids {
                if matches!(&message, TaskBoardMessage::SelectAllTasksInStatus(_)) || !app.task_board.task_board_selected_tasks.remove(&id) {
                    app.task_board.task_board_selected_tasks.insert(id);
                }
            }
            return iced::Task::none();
        }
        _ => {}
    }
    let message = match taskboard::update::logs::update_logs(
        taskboard::helpers::logs::TaskLogsState {
            task_board_logs_editor: &mut app.task_board.task_board_logs_editor,
            task_board_logs_auto_scroll: &mut app.task_board.task_board_logs_auto_scroll,
            task_board_logs_scroll_top_line: &mut app.task_board.task_board_logs_scroll_top_line,
            task_board_logs_scroll_remainder: &mut app.task_board.task_board_logs_scroll_remainder,
            task_board_logs_viewport_height: &mut app.task_board.task_board_logs_viewport_height,
            current_line_height: &mut app.preview_state.current_line_height,
            desktop_locale: &mut app.general_settings.desktop_locale,
            task_board_log_cache: &mut app.task_board.task_board_log_cache,
            task_board_tasks: &mut app.task_board.task_board_tasks,
            task_board_viewing_logs: &mut app.task_board.task_board_viewing_logs,
            task_board_logs_context_menu_open: &mut app.task_board.task_board_logs_context_menu_open,
            task_board_logs_context_menu_pos: &mut app.task_board.task_board_logs_context_menu_pos,
        },
        message,
    ) {
        Ok(()) => return iced::Task::none(),
        Err(message) => message,
    };

    let message = match taskboard::update::settings::update_settings(
        taskboard::update::settings::SettingsState {
            settings: &mut app.task_board.task_board_settings,
            worktree_desired_capacity: &mut app.task_board.task_board_worktree_desired_capacity,
            next_refresh_at_ms: &mut app.task_board.task_board_next_refresh_at_ms,
            next_scheduler_tick_at_ms: &mut app.task_board.task_board_next_scheduler_tick_at_ms,
            next_auto_promote_tick_at_ms: &mut app.task_board.task_board_next_auto_promote_tick_at_ms,
        },
        message,
    ) {
        Ok(()) => {
            save_settings(app);
            return iced::Task::none();
        }
        Err(message) => message,
    };

    if matches!(&message, TaskBoardMessage::SaveEditingTask)
        && !native_edit::prepare_save(app)
    {
        return app.show_localized_toast(crate::app::state::ToastKind::Warning, "请等待原生选项确认或重新选择", vec![]);
    }
    let saved_native = matches!(&message, TaskBoardMessage::EditingTaskSaved { project_path, task_id, result: Ok(()) }
        if app.resource_tabs.boards.project(&app.navigation_tabs).as_ref() == Some(project_path)
            && app.task_board.task_board_editing_task_id.as_ref() == Some(task_id)
            && app.task_board.task_board_draft.acp_native_selection.is_some());
    let focus_create_title = matches!(
        &message,
        TaskBoardMessage::CreateTask | TaskBoardMessage::ToggleImportMode(false)
    );
    let message = match taskboard::update::local::update_local(
        taskboard::update::local::LocalState {
            project_path: app.resource_tabs.boards.project(&app.navigation_tabs).as_deref(),
            clear_prompt_after_create: &mut app.task_board.task_board_clear_prompt_after_create,
            close_after_create: &mut app.task_board.task_board_close_after_create,
            close_after_edit: &mut app.task_board.task_board_close_after_edit,
            settings: &app.task_board.task_board_settings,
            create_modal_open: &mut app.task_board.task_board_create_modal_open,
            tasks: &mut app.task_board.task_board_tasks,
            logs_auto_scroll: &mut app.task_board.task_board_logs_auto_scroll,
            editing_task_id: &mut app.task_board.task_board_editing_task_id,
            detail_tab: &mut app.task_board.task_board_detail_tab,
            bulk_priority_input: &mut app.task_board.task_board_bulk_priority_input,
            column_has_vertical_scrollbar: &mut app.task_board.task_board_column_has_vertical_scrollbar,
            context_menu: &mut app.task_board.task_board_context_menu,
            create_submit_success: &mut app.task_board.task_board_create_submit_success,
            desc_editor: &mut app.task_board.task_board_desc_editor,
            draft: &mut app.task_board.task_board_draft,
            drag_pending: &mut app.task_board.task_board_drag_pending,
            dragging: &mut app.task_board.task_board_dragging,
            edit_submit_success: &mut app.task_board.task_board_edit_submit_success,
            filter_priority: &mut app.task_board.task_board_filter_priority,
            filter_status: &mut app.task_board.task_board_filter_status,
            is_import_mode: &mut app.task_board.task_board_is_import_mode,
            logs_context_menu_open: &mut app.task_board.task_board_logs_context_menu_open,
            logs_context_menu_pos: &mut app.task_board.task_board_logs_context_menu_pos,
            prompt_editor: &mut app.task_board.task_board_prompt_editor,
            selected_task: &mut app.task_board.task_board_selected_task,
            selected_tasks: &mut app.task_board.task_board_selected_tasks,
            settings_modal_open: &mut app.task_board.task_board_settings_modal_open,
            settings_modal_tab: &mut app.task_board.task_board_settings_modal_tab,
            sort_ascending: &mut app.task_board.task_board_sort_ascending,
            sort_by_priority: &mut app.task_board.task_board_sort_by_priority,
        },
        message,
    ) {
        Ok(effect) => {
            let task = apply_local_effect(app, effect, presentation);
            if saved_native {
                return iced::Task::batch([task, sync_agent_scheduler_status_for_current_project(app)]);
            }
            if let Some(parent) = subtask_parent
                && app.task_board.task_board_create_modal_open
                && let Some(project) = app.resource_tabs.boards.project(&app.navigation_tabs).clone()
            {
                let load = creation::update(app, taskboard::creation::Event::PickProject(project));
                app.task_board.create.parent_id = Some(parent);
                app.task_board.create.creating_subtask = true;
                return iced::Task::batch([
                    task,
                    load,
                    iced::widget::operation::focus(taskboard::panel::CREATE_TITLE_INPUT_ID),
                ]);
            }
            if focus_create_title && app.task_board.create.project_path.is_none() {
                app.task_board.task_board_draft.assignee.clear();
            }
            if focus_create_title
                && app.task_board.task_board_create_modal_open
                && !app.task_board.task_board_is_import_mode
            {
                return iced::Task::batch([
                    task,
                    iced::widget::operation::focus(taskboard::panel::CREATE_TITLE_INPUT_ID),
                ]);
            }
            return task;
        }
        Err(message) => message,
    };

    let message = match taskboard::update::bulk::update_bulk(bulk_state(app), message) {
        Err(message) => message,
        Ok(effect) => {
            use taskboard::update::bulk::BulkEffect;
            if matches!(&effect, BulkEffect::None) {
                return iced::Task::none();
            }
            let merge = matches!(&effect, BulkEffect::Merge(_));
            let Some(path) = app.resource_tabs.boards.project(&app.navigation_tabs).clone() else {
                return if merge {
                    iced::Task::done(Message::TaskBoard(Box::new(TaskBoardMessage::ManualMergeQueueTick)))
                } else {
                    iced::Task::none()
                };
            };
            let workflow_id = app.task_board.task_board_settings.workflow_id.clone();
            let recycle = match &effect {
                BulkEffect::Delete(ids) => {
                    recycle_assigned_task_worktrees_for_removal(app, ids)
                }
                _ => iced::Task::none(),
            };
            let action = iced::Task::perform(
                async move {
                    match effect {
                        BulkEffect::None => return Ok(()),
                        BulkEffect::Persist(tasks, label) => {
                            persist_updated_tasks_via_gateway(&path, &tasks, label, &workflow_id)
                                .await
                        }
                        BulkEffect::Merge(tasks) => {
                            persist_updated_tasks_via_gateway(
                                &path,
                                &tasks,
                                "手动批量合并入队",
                                &workflow_id,
                            )
                            .await
                        }
                        BulkEffect::Archive(ids) => {
                            send_archive_commands_via_gateway(&path, &ids).await
                        }
                        BulkEffect::Delete(ids) => delete_tasks_via_gateway(&path, &ids).await,
                        BulkEffect::Move(ids, status) => {
                            move_tasks_to_status_via_gateway(&path, &ids, status, &workflow_id)
                                .await
                        }
                    }
                },
                |result| Message::TaskBoard(Box::new(TaskBoardMessage::BulkActionCompleted(result))),
            );
            let tick = if merge {
                iced::Task::done(Message::TaskBoard(Box::new(TaskBoardMessage::ManualMergeQueueTick)))
            } else {
                iced::Task::none()
            };
            return iced::Task::batch([action, recycle, tick]);
        }
    };

    let project_path = app.resource_tabs.boards.project(&app.navigation_tabs).clone();
    let message = match taskboard::update::manual_worktree::update_manual_worktree(
        taskboard::update::manual_worktree::ManualWorktreeState {
            slot_recycle_in_flight: &mut app.task_board.task_board_worktree_slot_recycle_in_flight,
            task_board_worktree_snapshot: app.task_board.task_board_worktree_snapshot.as_ref(),
        },
        project_path,
        message,
    ) {
        Err(message) => message,
        Ok(effects) => return apply_worktree_effects(app, effects),
    };
    match &message {
        TaskBoardMessage::StartExecution
        | TaskBoardMessage::StopExecution
        | TaskBoardMessage::SchedulerDispatchLoaded { .. }
        | TaskBoardMessage::ExecutionTick
        | TaskBoardMessage::AgentSchedulerExecutionWakeCompleted(_)
        | TaskBoardMessage::AgentSchedulerCommandInFlightStatusTick { .. }
        | TaskBoardMessage::AutoMergeTick
        | TaskBoardMessage::AgentSchedulerAutoMergeWakeCompleted(_)
        | TaskBoardMessage::PromotePoolTasksTick
        | TaskBoardMessage::AgentSchedulerPoolWakeCompleted(_)
        | TaskBoardMessage::SimulateStep { .. }
        | TaskBoardMessage::ExecuteTask { .. } => {
            return execution_update::update(app, message);
        }
        TaskBoardMessage::TaskExecutionCompleted { .. }
        | TaskBoardMessage::TaskMergeCompleted { .. } => {
            return execution_results_update::update(app, message);
        }
        _ => {}
    }

    match message {
        TaskBoardMessage::OpenBoardTab => {
            let Some(path) = app.navigation_tabs.project_path.clone() else {
                return iced::Task::none();
            };
            open_tab(app, path)
        }
        TaskBoardMessage::ToggleBoard => {
            let Some(path) = app.navigation_tabs.project_path.clone() else {
                return iced::Task::none();
            };
            #[cfg(not(target_arch = "wasm32"))]
            if resource_tabs::panel_available(app) {
                if resource_tabs::board::active_id(app).is_some() {
                    return iced::Task::none();
                }
                if resource_tabs::active_promoted(app).is_none() {
                    return resource_tabs::board::open_panel(app);
                }
            }
            open_tab(app, path)
        }
        TaskBoardMessage::CloseBoard => {
            if let Some(id) = resource_tabs::board::active_id(app) {
                return resource_tabs::board::close(app, id);
            }
            crate::app::message::view::update(app, ViewMessage::TabClosed(TAB_ID.into()))
        }
        TaskBoardMessage::LoadTasks => {
            taskboard::helpers::settings::refresh_deadline(
                &mut app.task_board.task_board_next_refresh_at_ms,
                &app.task_board.task_board_settings,
            );
            let refresh_snapshot = maybe_schedule_worktree_snapshot_refresh(app, false);
            let work_projects = work_projects::refresh(app);
            let dispatch_status = execution_update::refresh_dispatch_config(app, None);
            if let Some(project_path) = app.resource_tabs.boards.project(&app.navigation_tabs) {
                let path = project_path.clone();
                return iced::Task::batch(vec![
                    refresh_snapshot,
                    dispatch_status,
                    sync_task_board_gateway_snapshot(path),
                    work_projects,
                ]);
            }
            iced::Task::batch([refresh_snapshot, work_projects, dispatch_status])
        }
        TaskBoardMessage::TasksLoaded { project_path, tasks } => {
            if !task_board_project_matches(app, &project_path) {
                return iced::Task::none();
            }
            projection_state(app).loaded(tasks);
            if let Some(task_id) = app.task_board.task_board_editing_task_id.clone() {
                sync_viewing_logs(app, &task_id);
            }
            close_missing_detail(app)
        }

        TaskBoardMessage::TaskStatusChanged { task_id, new_status } => {
            if let Some(project_path) = app.resource_tabs.boards.project(&app.navigation_tabs) {
                let path = project_path.clone();
                let task_id_clone = task_id.clone();
                let workflow_id = app.task_board.task_board_settings.workflow_id.clone();
                let target_status = new_status;
                return iced::Task::perform(
                    async move {
                        move_task_status_via_gateway(
                            &path,
                            &task_id_clone,
                            new_status,
                            &workflow_id,
                            None,
                        )
                        .await
                    },
                    move |result| {
                        Message::TaskBoard(Box::new(TaskBoardMessage::MoveTaskStatusCompleted {
                            target_status,
                            result,
                        }))
                    },
                );
            }
            iced::Task::none()
        }

        TaskBoardMessage::AddTaskFromInput(content) => {
            let task = {
                let runtime = app.current_session_runtime();
                let chat_model = app.chat_model_for_send(&runtime);
                taskboard::update::forms::task_from_input(
                    &content,
                    app.task_board.task_board_settings.default_priority,
                    initial_task_status_for_app(app),
                    taskboard::update::forms::InputModelSelection {
                        model: chat_model.as_deref().unwrap_or_default(),
                        task_mode_enabled: runtime.task_mode_enabled,
                        executor: runtime.task_mode_executor.clone(),
                    },
                    None,
                )
            };
            let Some(task) = task else {
                return iced::Task::none();
            };

            if let Some(project_path) = app.resource_tabs.boards.project(&app.navigation_tabs) {
                let path = project_path.clone();
                let result_project_path = path.clone();
                let task_for_result = task.clone();
                let workflow_id = app.task_board.task_board_settings.workflow_id.clone();
                let runtime = app.current_session_runtime_mut();
                runtime.input_editor = iced::widget::text_editor::Content::new();
                if app.session_state.active_session_id.is_none() {
                    let runtime = app.current_session_runtime();
                    app.session_state.input_editor = runtime.input_editor;
                }
                return iced::Task::perform(
                    async move {
                        create_task_via_agent_scheduler(path, task_for_result, workflow_id).await
                    },
                    move |result| match result {
                        Ok(created_task) => Message::TaskBoard(Box::new(TaskBoardMessage::TaskCreated {
                            project_path: result_project_path.clone(),
                            task: created_task,
                        })),
                        Err(e) => {
                            eprintln!("Failed to create task: {}", e);
                            Message::None
                        }
                    },
                );
            }
            iced::Task::none()
        }
        TaskBoardMessage::AddTaskFromInputWithOptions {
            content,
            priority,
            model,
            reasoning_effort,
        } => {
            if !accepts_task_mode_selection(app) {
                return app.show_localized_toast(crate::app::state::ToastKind::Warning, "该任务由工作流接管，请在阶段交接中修改原生选项。", vec![]);
            }
            if !crate::app::message::chat::input::task_mode::ready(app) { return iced::Task::none(); }
            let task = {
                let runtime = app.current_session_runtime();
                let chat_model = app.chat_model_for_send(&runtime);
                taskboard::update::forms::task_from_input(
                    &content,
                    app.task_board.task_board_settings.default_priority,
                    initial_task_status_for_app(app),
                    taskboard::update::forms::InputModelSelection {
                        model: chat_model.as_deref().unwrap_or_default(),
                        task_mode_enabled: runtime.task_mode_enabled,
                        executor: runtime.task_mode_executor.clone(),
                    },
                    Some(taskboard::update::forms::InputTaskOptions {
                        agent: runtime.task_picker.scope.as_ref().map(|scope| scope.agent.clone()),
                        acp_native_selection: runtime.task_picker.native.acp_native_selection().cloned(),
                        priority,
                        model,
                        reasoning_effort,
                    }),
                )
            };
            let Some(task) = task else {
                return iced::Task::none();
            };

            if let Some(project_path) = app.resource_tabs.boards.project(&app.navigation_tabs) {
                let path = project_path.clone();
                let result_project_path = path.clone();
                let task_for_result = task.clone();
                let workflow_id = app.task_board.task_board_settings.workflow_id.clone();
                let runtime = app.current_session_runtime_mut();
                runtime.input_editor = iced::widget::text_editor::Content::new();
                if app.session_state.active_session_id.is_none() {
                    let runtime = app.current_session_runtime();
                    app.session_state.input_editor = runtime.input_editor;
                }
                return iced::Task::perform(
                    async move {
                        create_task_via_agent_scheduler(path, task_for_result, workflow_id).await
                    },
                    move |result| match result {
                        Ok(created_task) => Message::TaskBoard(Box::new(TaskBoardMessage::TaskCreated {
                            project_path: result_project_path.clone(),
                            task: created_task,
                        })),
                        Err(e) => {
                            eprintln!("Failed to create task: {}", e);
                            Message::None
                        }
                    },
                );
            }
            iced::Task::none()
        }

        TaskBoardMessage::LogsViewerCloseContextMenu => {
            close_logs_context_menu(app);
            focus_editor_task(&app.task_board.task_board_logs_editor_id)
        }
        TaskBoardMessage::LogsViewerContextMenuCopy => {
            close_logs_context_menu(app);
            let (_outcome, task) =
                selection_copy_task(&app.task_board.task_board_logs_editor, &app.task_board.task_board_logs_editor_id);
            task
        }
        TaskBoardMessage::LogsViewerContextMenuCut => {
            close_logs_context_menu(app);
            let (_outcome, task) =
                selection_cut_task(&mut app.task_board.task_board_logs_editor, &app.task_board.task_board_logs_editor_id);
            task
        }
        TaskBoardMessage::LogsViewerContextMenuPaste => {
            close_logs_context_menu(app);
            paste_task(&app.task_board.task_board_logs_editor_id, |content| {
                Message::TaskBoard(Box::new(TaskBoardMessage::LogsViewerEditorAction(paste_action(content))))
            })
        }
        TaskBoardMessage::LogsViewerContextMenuDelete => {
            close_logs_context_menu(app);
            let (_outcome, task) = selection_delete_task(
                &mut app.task_board.task_board_logs_editor,
                &app.task_board.task_board_logs_editor_id,
            );
            task
        }

        TaskBoardMessage::ManualMergeQueueTick => start_manual_merge_queue_task(app),
        TaskBoardMessage::ShowBulkCatalog(active) => {
            app.task_board.bulk_catalog_open = active;
            if let Some(taskboard::bulk::CatalogField::Versions(field)) = active {
                app.task_board.bulk_release_status = field.initial_status();
            }
            app.task_board.bulk_catalog_query.clear();
            iced::Task::none()
        }
        TaskBoardMessage::PickBulkReleaseStatus(status) => {
            app.task_board.bulk_release_status = status;
            iced::Task::none()
        }
        TaskBoardMessage::SearchBulkCatalog(query) => {
            app.task_board.bulk_catalog_query = query;
            iced::Task::none()
        }
        TaskBoardMessage::SetBulkTaskType { status, task_type } => {
            let board = &app.task_board;
            if board.bulk_catalog_pending.is_some()
                || board.bulk_catalog_open != Some(taskboard::bulk::CatalogField::TaskType)
                || board.task_board_bulk_active_status != Some(status)
            {
                return iced::Task::none();
            }
            let Some(project_path) = app.resource_tabs.boards.project(&app.navigation_tabs).clone() else {
                return iced::Task::none();
            };
            let ids = board.task_board_tasks.iter().filter(|task| {
                task.status == status && task.task_type != task_type && !task.archived && !task.deleted
                    && board.task_board_selected_tasks.contains(&task.id)
                    && board.work_task_visible(&project_path, task, crate::app::views::task_board::configured_work_agent(app, task))
            }).map(|task| task.id.clone()).collect::<Vec<_>>();
            app.task_board.bulk_catalog_open = None;
            if ids.is_empty() {
                return iced::Task::none();
            }
            let generation = next_agent_scheduler_status_generation();
            app.task_board.bulk_catalog_pending = Some(generation);
            let reply_project = project_path.clone();
            iced::Task::perform(
                async move { persist_bulk_task_type_via_gateway(&project_path, &ids, task_type).await },
                move |result| TaskBoardMessage::BulkCatalogSaved {
                    project_path: reply_project.clone(), generation, result,
                }.into(),
            )
        }
        TaskBoardMessage::SetBulkTaskFlag { status, value } => {
            let board = &app.task_board;
            if board.bulk_catalog_pending.is_some() || board.task_board_bulk_active_status != Some(status) {
                return iced::Task::none();
            }
            let Some(project_path) = app.resource_tabs.boards.project(&app.navigation_tabs).clone() else {
                return iced::Task::none();
            };
            let ids = board.task_board_tasks.iter().filter(|task| {
                task.status == status && value.field().value(task) != value
                    && board.task_board_selected_tasks.contains(&task.id)
                    && board.work_task_visible(&project_path, task, crate::app::views::task_board::configured_work_agent(app, task))
            }).map(|task| task.id.clone()).collect::<Vec<_>>();
            if ids.is_empty() {
                return iced::Task::none();
            }
            let generation = next_agent_scheduler_status_generation();
            app.task_board.bulk_catalog_open = None;
            app.task_board.bulk_catalog_pending = Some(generation);
            let reply_project = project_path.clone();
            iced::Task::perform(
                async move { persist_task_flag_via_gateway(&project_path, &ids, value).await },
                move |result| TaskBoardMessage::BulkCatalogSaved {
                    project_path: reply_project.clone(), generation, result,
                }.into(),
            )
        }
        TaskBoardMessage::SetBulkCatalogEntry { status, field, id, selected } => {
            let board = &mut app.task_board;
            if board.bulk_catalog_pending.is_some()
                || board.bulk_catalog_open != Some(field)
                || board.task_board_bulk_active_status != Some(status)
            {
                return iced::Task::none();
            }
            let Some(project_path) = app.resource_tabs.boards.project(&app.navigation_tabs).clone() else {
                return iced::Task::none();
            };
            let ids = taskboard::bulk::selected_task_ids_for_status(
                &board.task_board_tasks, &board.task_board_selected_tasks, status,
            );
            let generation = next_agent_scheduler_status_generation();
            board.bulk_catalog_pending = Some(generation);
            let reply_project = project_path.clone();
            iced::Task::perform(
                async move {
                    persist_bulk_catalog_via_gateway(&project_path, &ids, field, id, selected).await
                },
                move |result| TaskBoardMessage::BulkCatalogSaved {
                    project_path: reply_project.clone(), generation, result,
                }.into(),
            )
        }
        TaskBoardMessage::BulkCatalogSaved { project_path, generation, result } => {
            if !task_board_project_matches(app, &project_path)
                || app.task_board.bulk_catalog_pending != Some(generation)
            {
                return iced::Task::none();
            }
            app.task_board.bulk_catalog_pending = None;
            app.task_board.task_board_workflow_generation = next_agent_scheduler_status_generation();
            let feedback = match result {
                Ok(()) => iced::Task::none(),
                Err(error) => app.show_error_toast(error),
            };
            iced::Task::batch([sync_agent_scheduler_status(project_path), feedback])
        }
        TaskBoardMessage::BulkActionCompleted(result) => {
            let messages = taskboard::update::bulk::completion_messages(
                app.task_board.task_board_manual_merge_queue.is_empty(),
            );
            if let Err(error) = result {
                app.push_notification(error);
            }
            iced::Task::batch(
                messages.into_iter().map(|message| iced::Task::done(Message::TaskBoard(Box::new(message)))),
            )
        }
        TaskBoardMessage::MoveTaskStatusCompleted { target_status, result } => {
            let messages = taskboard::update::bulk::move_completion_messages(
                &result,
                target_status,
                app.task_board.scheduler_dispatch_enabled == Some(true),
            );
            if let Err(error) = result {
                app.push_notification(error);
            }
            iced::Task::batch(
                messages.into_iter().map(|message| iced::Task::done(Message::TaskBoard(Box::new(message)))),
            )
        }

        TaskBoardMessage::WorktreePoolMaintained { project_path, result } => {
            if !task_board_project_matches(app, &project_path) {
                return iced::Task::none();
            }
            let effect = taskboard::update::worktree::SnapshotState {
                snapshot: &mut app.task_board.task_board_worktree_snapshot,
                loading: &mut app.task_board.task_board_worktree_snapshot_loading,
                last_refresh: &mut app.task_board.task_board_last_worktree_snapshot_at_ms,
            }
            .maintained(
                &mut app.task_board.task_board_worktree_maintenance_in_flight,
                &mut app.task_board.task_board_tasks,
                result,
                now_ms(),
            );
            match effect {
                taskboard::update::worktree::MaintenanceEffect::None => iced::Task::none(),
                taskboard::update::worktree::MaintenanceEffect::Refresh => {
                    maybe_schedule_worktree_snapshot_refresh(app, true)
                }
                taskboard::update::worktree::MaintenanceEffect::Persist => app.resource_tabs.boards.project(&app.navigation_tabs)
                    .as_deref()
                    .map(|path| iced::Task::batch(build_persist_tasks(path, &app.task_board.task_board_tasks)))
                    .unwrap_or_else(iced::Task::none),
            }
        }

        TaskBoardMessage::WorktreeSnapshotLoaded { project_path, result } => {
            if !task_board_project_matches(app, &project_path) {
                return iced::Task::none();
            }
            snapshot_state(app).loaded(result, now_ms());
            iced::Task::none()
        }

        TaskBoardMessage::TaskRemovalWorktreeRecycled { project_path, task_id, result } => {
            if !task_board_project_matches(app, &project_path) {
                return iced::Task::none();
            }
            if let Err(error) = result {
                app.push_localized_notification(
                    "任务 %s worktree 回收失败: %s",
                    vec![
                        (task_id).to_string().into(),
                        (truncate_for_ui(&error, TASK_LOG_UI_MAX_DETAIL_CHARS)).to_string().into(),
                    ],
                );
            }
            maybe_schedule_worktree_snapshot_refresh(app, true)
        }

        TaskBoardMessage::EditingTaskPropertySaved {
            project_path, task_id, field_id, submission, generation, result,
        } => {
            if !task_board_project_matches(app, &project_path)
                || app.task_board.task_property_save_in_progress != Some(generation)
            {
                return iced::Task::none();
            }
            let board = &mut app.task_board;
            board.task_property_save_in_progress = None;
            let editing_task = board.task_board_editing_task_id.as_ref() == Some(&task_id);
            let open = editing_task
                && board.detail.editor == Some(Field::Custom)
                && board.detail.property_id.as_ref() == Some(&field_id);
            let value = match result {
                Ok(value) => value,
                Err(error) => {
                    if editing_task
                        && submission.is_some()
                        && !(open && submission == Some(PropertySubmission::Input))
                    {
                        board.task_board_draft.property_changes.remove(&field_id);
                    }
                    return app.show_error_toast(error);
                }
            };
            let update = |task: &mut Task| {
                if let Some(value) = value.as_ref() {
                    task.properties.insert(field_id.clone(), value.clone());
                } else {
                    task.properties.remove(&field_id);
                }
            };
            if let Some(task) = board.task_board_tasks.iter_mut().find(|task| task.id == task_id) {
                update(task);
            }
            if let Some(task) = board.task_board_viewing_logs.as_mut().filter(|task| task.id == task_id) {
                update(task);
            }
            if editing_task {
                board.task_board_draft.property_changes.remove(&field_id);
            }
            let feedback = match submission {
                Some(PropertySubmission::Input) if open => {
                    detail_update::close_property_picker(&mut board.detail);
                    iced::Task::none()
                }
                Some(PropertySubmission::ListItem) if open => {
                    board.detail.input.clear();
                    iced::widget::operation::focus(PROPERTY_INPUT_ID)
                }
                Some(_) => iced::Task::none(),
                None => app.show_localized_toast(
                    crate::app::state::ToastKind::Success,
                    "任务属性已保存",
                    vec![],
                ),
            };
            app.task_board.task_board_workflow_generation = next_agent_scheduler_status_generation();
            iced::Task::batch([sync_agent_scheduler_status(project_path), feedback])
        }

        TaskBoardMessage::EditingTaskLabelsSaved { project_path, task_id, generation, result } => {
            if !task_board_project_matches(app, &project_path)
                || app.task_board.task_label_save_in_progress != Some(generation)
            {
                return iced::Task::none();
            }
            let board = &mut app.task_board;
            board.task_label_save_in_progress = None;
            if !board.task_board_create_modal_open {
                board.task_board_draft.label_ids = None;
            }
            let label_ids = match result {
                Ok(label_ids) => label_ids,
                Err(error) => return app.show_error_toast(error),
            };
            if let Some(task) = board.task_board_tasks.iter_mut().find(|task| task.id == task_id) {
                task.label_ids.clone_from(&label_ids);
            }
            if let Some(task) = board.task_board_viewing_logs.as_mut().filter(|task| task.id == task_id) {
                task.label_ids = label_ids;
            }
            board.task_board_workflow_generation = next_agent_scheduler_status_generation();
            sync_agent_scheduler_status(project_path)
        }

        TaskBoardMessage::EditingTaskReleasesSaved { field, project_path, task_id, generation, result } => {
            if !task_board_project_matches(app, &project_path)
                || app.task_board.task_release_save_in_progress != Some(generation)
            {
                return iced::Task::none();
            }
            let board = &mut app.task_board;
            board.task_release_save_in_progress = None;
            let release_ids = match result {
                Ok(release_ids) => release_ids,
                Err(error) => return app.show_error_toast(error),
            };
            if let Some(task) = board.task_board_tasks.iter_mut().find(|task| task.id == task_id) {
                task.version_ids_mut(field).clone_from(&release_ids);
            }
            if let Some(task) = board.task_board_viewing_logs.as_mut().filter(|task| task.id == task_id) {
                *task.version_ids_mut(field) = release_ids;
            }
            board.task_board_workflow_generation = next_agent_scheduler_status_generation();
            sync_agent_scheduler_status(project_path)
        }

        TaskBoardMessage::EditingTaskModulesSaved { project_path, task_id, generation, result } => {
            if !task_board_project_matches(app, &project_path)
                || app.task_board.task_module_save_in_progress != Some(generation)
            {
                return iced::Task::none();
            }
            let board = &mut app.task_board;
            board.task_module_save_in_progress = None;
            if !board.task_board_create_modal_open {
                board.task_board_draft.module_ids = None;
            }
            let module_ids = match result {
                Ok(module_ids) => module_ids,
                Err(error) => return app.show_error_toast(error),
            };
            if let Some(task) = board.task_board_tasks.iter_mut().find(|task| task.id == task_id) {
                task.module_ids.clone_from(&module_ids);
            }
            if let Some(task) = board.task_board_viewing_logs.as_mut().filter(|task| task.id == task_id) {
                task.module_ids = module_ids;
            }
            board.task_board_workflow_generation = next_agent_scheduler_status_generation();
            sync_agent_scheduler_status(project_path)
        }

        TaskBoardMessage::ScheduledTasksRefresh { project_path, refresh_at_ms } => {
            if app.task_board.scheduled_tasks_refresh.as_ref() != Some(&(project_path.clone(), refresh_at_ms)) {
                return iced::Task::none();
            }
            app.task_board.scheduled_tasks_refresh = None;
            if app.task_board_active() && task_board_project_matches(app, &project_path) {
                sync_task_board_gateway_snapshot(project_path)
            } else {
                iced::Task::none()
            }
        }
        TaskBoardMessage::AgentSchedulerStatusLoaded { project_path, generation, result } => {
            if !task_board_project_matches(app, &project_path)
                || generation < app.task_board.task_board_workflow_generation
            {
                return iced::Task::none();
            }
            let was_loading = std::mem::take(&mut app.task_board.task_board_loading);
            let response = match result {
                Ok(response) => response,
                Err(error) => {
                    app.task_board.work_sidebar_opening_task = None;
                    sidebar_projects::active_load_failed(app, &project_path);
                    if !was_loading && agent_scheduler_gateway_unavailable(&error) {
                        tracing::debug!(
                            error = %error,
                            "agent scheduler status sync skipped because gateway is unavailable"
                        );
                        return iced::Task::none();
                    }
                    tracing::warn!(error = %error, "agent scheduler status sync failed");
                    return app.show_localized_toast(
                        crate::app::state::ToastKind::Warning,
                        "同步 Agent Scheduler 状态失败: %s",
                        vec![truncate_for_ui(&error, TASK_LOG_UI_MAX_DETAIL_CHARS).into()],
                    );
                }
            };
            app.task_board.task_board_workflow_generation = generation;
            let response_project_id = response.project_id.clone();
            super::work_view_prefs::set_task_viewer(
                app,
                &project_path,
                response_project_id.as_ref(),
                response.read_model.viewer_id.as_deref(),
            );
            app.task_board.work_project_progress = response.read_model.project_progress;
            if generation >= app.task_board.task_labels_generation {
                app.task_board.task_labels_generation = generation;
                app.task_board.task_labels.clone_from(&response.read_model.labels);
            }
            if generation >= app.task_board.task_releases_generation {
                app.task_board.task_releases_generation = generation;
                app.task_board.task_releases.clone_from(&response.read_model.releases);
            }
            if generation >= app.task_board.task_modules_generation {
                app.task_board.task_modules_generation = generation;
                app.task_board.task_modules.clone_from(&response.read_model.modules);
            }
            if generation >= app.task_board.task_properties_generation {
                app.task_board.task_properties_generation = generation;
                app.task_board.task_properties.clone_from(&response.read_model.properties);
            }
            app.task_board.blocked_task_dependencies = response
                .tasks
                .iter()
                .filter_map(|task| {
                    let vw_api_agent_scheduler::AgentSchedulerDispatchBlockerDto::ExplicitDependency {
                        task_ids,
                    } = task.read_model.dispatch_blocker.as_ref()? else { return None };
                    Some((task.task_id.as_ref().to_owned(), task_ids.clone()))
                })
                .collect();
            app.task_board.task_subtask_phases = response.tasks.iter().filter_map(|task| {
                task.read_model.subtask_phase.map(|phase| (task.task_id.as_ref().to_owned(), phase))
            }).collect();
            app.task_board.blocked_subtask_phases = response.tasks.iter().filter_map(|task| {
                let vw_api_agent_scheduler::AgentSchedulerDispatchBlockerDto::SubtaskPhase { phase, .. } =
                    task.read_model.dispatch_blocker.as_ref()? else { return None };
                Some((task.task_id.as_ref().to_owned(), *phase))
            }).collect();
            app.task_board.task_parent_ids = response
                .tasks
                .iter()
                .chain(&response.read_model.archived_tasks)
                .filter_map(|task| {
                    task.read_model.parent_task_id.as_ref().map(|parent| {
                        (task.task_id.as_ref().to_owned(), parent.clone())
                    })
                })
                .collect();
            let updated_tasks = apply_agent_scheduler_status(app, response);
            native_edit::refresh(app);
            let followup_ticks =
                schedule_agent_scheduler_status_followup_ticks(app, &updated_tasks);
            let due_refresh = if app.task_board_active() {
                refresh_when_schedule_is_due(app, &project_path)
            } else {
                iced::Task::none()
            };
            let close_detail = close_missing_detail(app);
            let open_sidebar_task = sidebar_projects::open_loaded_task(app, &project_path);
            let refresh_prompt_images = detail_update::refresh_prompt_images(app);
            let refresh_progress = work_project_progress::load(app, false);
            let refresh_activity = work_project_activity::refresh_preview(app);
            let viewed_task = app.task_board.task_board_viewing_logs.as_ref().map(|task| task.id.clone());
            iced::Task::batch(vec![
                sync_agent_scheduler_logs(project_path, response_project_id, generation, viewed_task),
                followup_ticks,
                due_refresh,
                close_detail,
                open_sidebar_task,
                refresh_prompt_images,
                refresh_progress,
                refresh_activity,
            ])
        }
        TaskBoardMessage::TaskResultPersistenceCompleted { project_path, task_id, result } => {
            if !task_board_project_matches(app, &project_path) {
                return iced::Task::none();
            }
            projection_state(app).acknowledge(&task_id, &result);
            let sync = sync_agent_scheduler_status_for_current_project(app);
            if let Err(error) = result {
                return iced::Task::batch(vec![
                    app.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "保存任务结果失败: %s",
                        vec![truncate_for_ui(&error, TASK_LOG_UI_MAX_DETAIL_CHARS).into()],
                    ),
                    sync,
                ]);
            }
            sync
        }
        TaskBoardMessage::AgentSchedulerLogsLoaded {
            project_path,
            generation,
            requested_task_id,
            result,
        } => {
            if !task_board_project_matches(app, &project_path)
                || generation < app.task_board.task_board_workflow_generation
            {
                return iced::Task::none();
            }
            let mut responses = match result {
                Ok(response) => response,
                Err(error) => {
                    tracing::warn!(error = %error, "agent scheduler logs sync failed");
                    if requested_task_id.is_some()
                        && requested_task_id == app.task_board.task_board_editing_task_id
                        && app.task_board.task_board_detail_tab == TaskBoardDetailTab::Logs
                    {
                        return app.show_localized_toast(
                            crate::app::state::ToastKind::Warning,
                            "加载任务日志失败: %s",
                            vec![truncate_for_ui(&error, TASK_LOG_UI_MAX_DETAIL_CHARS).into()],
                        );
                    }
                    return iced::Task::none();
                }
            };
            let history = execution_sessions::sync(app, &project_path, generation, &mut responses);
            let _updated_tasks = apply_agent_scheduler_logs(app, responses);
            history
        }

        TaskBoardMessage::ImportFilePick => {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
                iced::Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .add_filter(i18n.__("导入文件"), &["json", "csv", "tsv"])
                            .pick_file()
                            .await
                            .map(|handle| handle.path().to_string_lossy().to_string())
                    },
                    |picked| Message::TaskBoard(Box::new(TaskBoardMessage::ImportFilePicked(picked))),
                )
            }
            #[cfg(target_arch = "wasm32")]
            {
                app.push_localized_notification("当前平台暂不支持文件选择，请粘贴内容导入", vec![]);
                iced::Task::none()
            }
        }
        TaskBoardMessage::ImportFilePicked(picked) => {
            if let Some(path) = picked {
                let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
                return iced::Task::perform(
                    async move {
                        std::fs::read_to_string(&path)
                            .map_err(|e| format!("{} · {e}", i18n.__("读取导入文件失败")))
                    },
                    |result| Message::TaskBoard(Box::new(TaskBoardMessage::ImportFileLoaded(result))),
                );
            }
            iced::Task::none()
        }

        _ => iced::Task::none(),
    }
}

fn save_editing_task_property(
    app: &mut App,
    task_id: &str,
    field_id: &str,
    submission: Option<PropertySubmission>,
) -> iced::Task<Message> {
    let board = &mut app.task_board;
    if board.task_property_save_in_progress.is_some()
        || board.task_board_editing_task_id.as_deref() != Some(task_id)
    {
        return iced::Task::none();
    }
    let (Some(project_path), Some(value)) = (
        app.resource_tabs.boards.project(&app.navigation_tabs).clone(),
        board.task_board_draft.property_changes.get(field_id).cloned(),
    ) else {
        return iced::Task::none();
    };
    let generation = next_agent_scheduler_status_generation();
    board.task_property_save_in_progress = Some(generation);
    let result_project = project_path.clone();
    let (task_id, field_id) = (task_id.to_owned(), field_id.to_owned());
    let (result_task, result_field) = (task_id.clone(), field_id.clone());
    iced::Task::perform(
        async move {
            persist_task_property_via_gateway(&project_path, &task_id, &field_id, value).await
        },
        move |result| {
            TaskBoardMessage::EditingTaskPropertySaved {
                project_path: result_project.clone(),
                task_id: result_task.clone(),
                field_id: result_field.clone(),
                submission,
                generation,
                result,
            }
            .into()
        },
    )
}

fn close_missing_detail(app: &mut crate::app::App) -> iced::Task<Message> {
    let board = &app.task_board;
    if board.task_board_viewing_logs.as_ref().is_some_and(|viewing| {
        !board.task_board_tasks.iter().any(|task| task.id == viewing.id)
    }) {
        return close_task_detail(app);
    }
    iced::Task::none()
}

fn apply_local_effect(
    app: &mut crate::app::App,
    effect: taskboard::update::local::LocalEffect,
    presentation: DetailPresentation,
) -> iced::Task<Message> {
    use taskboard::update::local::LocalEffect;
    match effect {
        LocalEffect::OpenSession(task_id) => {
            app.task_board.show_task_board = false;
            iced::Task::done(Message::TaskBoard(Box::new(TaskBoardMessage::TaskStatusChanged {
                task_id,
                new_status: TaskStatus::Pending,
            })))
        }
        LocalEffect::OpenDetail(task) => {
            app.task_board.native_editor = native_edit::editor(app, &task);
            let close_employees = set_employee_panel(app, false);
            let automatic = matches!(presentation, DetailPresentation::Inline { automatic: true });
            app.task_board.work_detail_inline = matches!(presentation, DetailPresentation::Inline { .. });
            app.task_board.work_detail_automatic = automatic;
            app.task_board.work_log = None;
            app.task_board.form_prompt = Default::default();
            #[cfg(not(target_arch = "wasm32"))]
            app.task_quick_actions.board.close();
            app.task_board.task_board_draft.label_ids = None;
            app.task_board.task_board_draft.affected_version_ids = None;
            app.task_board.task_board_draft.release_ids = None;
            app.task_board.task_board_draft.module_ids = None;
            app.task_board.task_board_draft.property_changes.clear();
            close_logs_context_menu(app);
            let record_view = if automatic {
                iced::Task::none()
            } else {
                super::work_view_prefs::record_task_view(app, &task.id)
            };
            set_viewing_logs(app, Some(task));
            let load = detail_update::open(app);
            let sync_logs = apply_local_effect(app, LocalEffect::SyncLogs, presentation);
            #[cfg(not(target_arch = "wasm32"))]
            let quick_actions = crate::app::views::task_board::modals::quick_actions::load_sidebar(app);
            iced::Task::batch([
                close_employees,
                record_view,
                load,
                sync_logs,
                #[cfg(not(target_arch = "wasm32"))]
                quick_actions,
            ])
        }
        LocalEffect::SyncLogs => {
            flush_running_task_logs_throttled(app, true, web_time::Instant::now());
            let viewing = app.task_board.task_board_viewing_logs.clone();
            sync_task_logs_editor(app, viewing.as_ref());
            match (app.resource_tabs.boards.project(&app.navigation_tabs).clone(), viewing) {
                (Some(path), Some(task)) => sync_agent_scheduler_logs_for_project_path(path, task.id),
                _ => iced::Task::none(),
            }
        }
        LocalEffect::Preference(key, value) => {
            app.save_desktop_preference(key, serde_json::Value::Bool(value))
        }
        LocalEffect::None => iced::Task::none(),
        LocalEffect::CloseDetail => {
            app.task_board.native_editor = None;
            crate::app::subagents::execution::close(app);
            app.task_board.work_detail_inline = false;
            app.task_board.work_detail_automatic = false;
            app.task_board.detail = Default::default();
            app.task_board.form_prompt = Default::default();
            #[cfg(not(target_arch = "wasm32"))]
            app.task_quick_actions.board.close();
            app.task_board.task_board_draft.label_ids = None;
            app.task_board.task_board_draft.affected_version_ids = None;
            app.task_board.task_board_draft.release_ids = None;
            app.task_board.task_board_draft.module_ids = None;
            app.task_board.task_board_draft.property_changes.clear();
            close_logs_context_menu(app);
            set_viewing_logs(app, None);
            iced::Task::none()
        }
        LocalEffect::ClearSuccess(create) => {
            if create && app.task_board.task_board_clear_prompt_after_create {
                app.task_board.form_prompt = Default::default();
            }
            crate::app::message::after(
                std::time::Duration::from_secs(2),
                Message::TaskBoard(Box::new(if create {
                    TaskBoardMessage::ClearCreateSubmitSuccess
                } else {
                    TaskBoardMessage::ClearEditSubmitSuccess
                })),
            )
        }
        LocalEffect::Persist(task, native_patch) => {
            let Some(path) = app.resource_tabs.boards.project(&app.navigation_tabs).clone() else {
                return iced::Task::none();
            };
            let result_project_path = path.clone();
            let task_id = task.id.clone();
            let workflow_id = app.task_board.task_board_settings.workflow_id.clone();
            iced::Task::perform(
                async move {
                    let mut commands = taskboard::bulk::persist_updated_tasks_commands(&[task], "保存任务编辑", &workflow_id);
                    if let Some(patch) = commands.first_mut().and_then(|cmd| cmd.payload.metadata_update.as_mut()) {
                        patch.acp_native_selection = native_patch;
                    }
                    submit_agent_scheduler_bulk_command(&path, commands, "保存任务编辑").await
                },
                move |result| Message::TaskBoard(Box::new(TaskBoardMessage::EditingTaskSaved {
                    project_path: result_project_path.clone(),
                    task_id: task_id.clone(),
                    result,
                })),
            )
        }
        LocalEffect::Create(task) => {
            if !board_accepts_native_selection(
                &app.task_board.task_board_settings, task.status, task.agent.as_deref(), task.acp_native_selection.as_ref(),
            ) {
                return app.show_localized_toast(crate::app::state::ToastKind::Warning, "该任务由工作流接管，请在阶段交接中修改原生选项。", vec![]);
            }
            let Some(path) = app.resource_tabs.boards.project(&app.navigation_tabs).clone() else {
                return iced::Task::none();
            };
            let result_project_path = path.clone();
            let workflow_id = app.task_board.task_board_settings.workflow_id.clone();
            iced::Task::perform(
                async move { create_task_via_agent_scheduler(path, task, workflow_id).await },
                move |result| match result {
                    Ok(task) => Message::TaskBoard(Box::new(TaskBoardMessage::TaskCreated {
                        project_path: result_project_path.clone(),
                        task,
                    })),
                    Err(e) => {
                        eprintln!("Failed to create task: {}", e);
                        Message::None
                    }
                },
            )
        }
        LocalEffect::Delete(id) => {
            let Some(path) = app.resource_tabs.boards.project(&app.navigation_tabs).clone() else {
                return iced::Task::none();
            };
            let recycle = recycle_assigned_task_worktree_for_removal(app, &id);
            let command = iced::Task::perform(
                async move { delete_tasks_via_gateway(&path, &[id]).await },
                |r| Message::TaskBoard(Box::new(TaskBoardMessage::BulkActionCompleted(r))),
            );
            iced::Task::batch([command, recycle])
        }
        LocalEffect::Archive(ids) => {
            let Some(path) = app.resource_tabs.boards.project(&app.navigation_tabs).clone() else {
                return iced::Task::none();
            };
            iced::Task::perform(
                async move { send_archive_commands_via_gateway(&path, &ids).await },
                |r| Message::TaskBoard(Box::new(TaskBoardMessage::BulkActionCompleted(r))),
            )
        }
        LocalEffect::Move(id, status, order_no) => {
            let Some(path) = app.resource_tabs.boards.project(&app.navigation_tabs).clone() else {
                return iced::Task::none();
            };
            let workflow_id = app.task_board.task_board_settings.workflow_id.clone();
            iced::Task::perform(
                async move {
                    move_task_status_via_gateway(&path, &id, status, &workflow_id, order_no).await
                },
                move |result| {
                    Message::TaskBoard(Box::new(TaskBoardMessage::MoveTaskStatusCompleted {
                        target_status: status,
                        result,
                    }))
                },
            )
        }
    }
}

fn apply_worktree_effects(
    app: &mut crate::app::App,
    effects: Vec<taskboard::update::manual_worktree::WorktreeEffect>,
) -> iced::Task<Message> {
    use taskboard::update::manual_worktree::WorktreeEffect;
    let mut tasks = Vec::new();
    for effect in effects {
        let task = match effect {
            WorktreeEffect::Notify(text, args) => {
                app.push_localized_notification(text, args);
                iced::Task::none()
            }
            WorktreeEffect::Toast(kind, text, args) => app.show_localized_toast(kind, text, args),
            WorktreeEffect::ExpandNotifications => {
                app.notification_state.notifications_expanded = true;
                iced::Task::none()
            }
            WorktreeEffect::Recycle(path, id) => iced::Task::perform(
                recycle_worktree_slot_via_gateway(path, id),
                |(slot_id, result)| {
                    Message::TaskBoard(Box::new(TaskBoardMessage::WorktreeSlotRecycled { slot_id, result }))
                },
            ),
            WorktreeEffect::Refresh(force) => maybe_schedule_worktree_snapshot_refresh(app, force),
        };
        tasks.push(task);
    }
    iced::Task::batch(tasks)
}

fn projection_state(
    app: &mut crate::app::App,
) -> taskboard::update::projection::BoardProjection<'_> {
    taskboard::update::projection::BoardProjection {
        logs: desktop_task_board::helpers::logs::TaskLogsState {
            task_board_logs_editor: &mut app.task_board.task_board_logs_editor,
            task_board_logs_auto_scroll: &mut app.task_board.task_board_logs_auto_scroll,
            task_board_logs_scroll_top_line: &mut app.task_board.task_board_logs_scroll_top_line,
            task_board_logs_scroll_remainder: &mut app.task_board.task_board_logs_scroll_remainder,
            task_board_logs_viewport_height: &mut app.task_board.task_board_logs_viewport_height,
            current_line_height: &mut app.preview_state.current_line_height,
            desktop_locale: &mut app.general_settings.desktop_locale,
            task_board_log_cache: &mut app.task_board.task_board_log_cache,
            task_board_tasks: &mut app.task_board.task_board_tasks,
            task_board_viewing_logs: &mut app.task_board.task_board_viewing_logs,
            task_board_logs_context_menu_open: &mut app.task_board.task_board_logs_context_menu_open,
            task_board_logs_context_menu_pos: &mut app.task_board.task_board_logs_context_menu_pos,
        },
        executor: &mut app.task_board.task_board_executor,
        pending: &mut app.task_board.task_board_tasks_pending_persistence,
        selected: &mut app.task_board.task_board_selected_tasks,
        loading: &mut app.task_board.task_board_loading,
        settings: &mut app.task_board.task_board_settings,
    }
}
