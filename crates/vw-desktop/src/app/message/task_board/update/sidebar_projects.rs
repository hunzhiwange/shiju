use super::{
    TaskBoardMessage, load_task_board_snapshot, next_agent_scheduler_status_generation,
    open_work_project, sync_task_board_gateway_snapshot, update,
};
use crate::app::state::ToastKind;
use crate::app::{App, Message, Screen};
use desktop_task_board::update::projection::task_from_agent_scheduler_snapshot;
use desktop_task_board::work_views::{SidebarProjectPreview, SidebarProjectTask, WorkProjectTab};
use desktop_task_model::task_workflow_from_snapshot;
use iced::Task;
use std::cmp::Reverse;

pub(super) fn toggle(app: &mut App, path: String) -> Task<Message> {
    if app.task_board.work_sidebar_projects.remove(&path).is_some()
        || !app.workspace_state.recent_projects.contains(&path)
    {
        return Task::none();
    }
    app.task_board.work_sidebar_projects.entry(path.clone()).or_default();
    if app.navigation_tabs.project_path.as_ref() == Some(&path) {
        Task::none()
    } else {
        refresh(app, path)
    }
}

pub(super) fn activate(app: &mut App, active_path: &str) -> Task<Message> {
    let projects = &mut app.task_board.work_sidebar_projects;
    projects.retain(|path, _| {
        path == active_path || app.workspace_state.recent_projects.contains(path)
    });
    if let Some(active) = projects.get_mut(active_path) {
        active.preview = None;
    }
    let paths = projects
        .iter()
        .filter(|(path, project)| path.as_str() != active_path && project.preview.is_none())
        .map(|(path, _)| path.clone())
        .collect::<Vec<_>>();
    Task::batch(paths.into_iter().map(|path| refresh(app, path)))
}

pub(super) fn refresh(app: &mut App, path: String) -> Task<Message> {
    let Some(project) = app.task_board.work_sidebar_projects.get_mut(&path) else {
        return Task::none();
    };
    if app.navigation_tabs.project_path.as_ref() == Some(&path) {
        project.preview = None;
        app.task_board.task_board_loading = true;
        return sync_task_board_gateway_snapshot(path);
    }
    let generation = next_agent_scheduler_status_generation();
    project.preview = Some(SidebarProjectPreview::Loading(generation));
    let request_path = path.clone();
    Task::perform(
        async move {
            let snapshot = load_task_board_snapshot(&request_path).await.ok()?;
            let workflow =
                snapshot.read_model.workflow.as_ref().and_then(task_workflow_from_snapshot);
            let read = super::super::work_view_prefs::project_read_task_ids(&request_path);
            let mut tasks: Vec<_> = snapshot
                .tasks
                .iter()
                .filter(|task| !task.read_model.archived)
                .map(|item| {
                    let task = task_from_agent_scheduler_snapshot(item);
                    let unread = read.as_ref().is_some_and(|ids| !ids.contains(&task.id));
                    SidebarProjectTask::from_task(&task, unread, workflow.as_ref())
                })
                .collect();
            tasks.sort_by_key(|task| Reverse((task.updated_at_ms, task.created_at_ms)));
            Some(tasks)
        },
        move |result| {
            TaskBoardMessage::SidebarProjectTasksLoaded {
                project_path: path.clone(),
                generation,
                result,
            }
            .into()
        },
    )
}

pub(super) fn loaded(
    app: &mut App,
    path: &str,
    generation: u64,
    result: Option<Vec<SidebarProjectTask>>,
) {
    if let Some(project) = app.task_board.work_sidebar_projects.get_mut(path)
        && matches!(project.preview.as_ref(), Some(SidebarProjectPreview::Loading(request)) if *request == generation)
    {
        project.preview =
            Some(result.map_or(SidebarProjectPreview::Failed, SidebarProjectPreview::Ready));
    }
}

pub(super) fn open_task(app: &mut App, project_path: String, task_id: String) -> Task<Message> {
    if app.navigation_tabs.project_path.as_ref() == Some(&project_path) {
        return update(app, TaskBoardMessage::OpenTaskDetail { project_path, task_id });
    }
    let open = open_work_project(app, &project_path, true);
    if app.navigation_tabs.screen == Screen::TaskBoard
        && app.navigation_tabs.project_path.as_ref() == Some(&project_path)
    {
        if let Some(project) = &mut app.task_board.work_project {
            project.tab = WorkProjectTab::Tasks;
        }
        app.task_board.work_sidebar_opening_task = Some((project_path, task_id));
    }
    open
}

pub(super) fn active_load_failed(app: &mut App, path: &str) {
    if let Some(project) = app.task_board.work_sidebar_projects.get_mut(path) {
        project.preview = Some(SidebarProjectPreview::Failed);
    }
}

pub(super) fn open_loaded_task(app: &mut App, path: &str) -> Task<Message> {
    if let Some(project) = app.task_board.work_sidebar_projects.get_mut(path) {
        project.preview = None;
    }
    let Some((project_path, task_id)) = app.task_board.work_sidebar_opening_task.take() else {
        return Task::none();
    };
    if project_path != path || app.navigation_tabs.screen != Screen::TaskBoard {
        return Task::none();
    }
    if !app.task_board.task_board_tasks.iter().any(|task| task.id == task_id && !task.deleted) {
        return app.show_localized_toast(ToastKind::Info, "任务不存在或已删除", vec![]);
    }
    update(app, TaskBoardMessage::OpenTaskDetail { project_path, task_id })
}
