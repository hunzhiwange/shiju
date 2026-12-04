use super::next_agent_scheduler_status_generation;
use crate::app::{App, Message, Screen};
use desktop_task_board::message::TaskBoardMessage;
use desktop_task_board::state::WorkProjectSnapshot;
use desktop_task_board::update::projection::task_from_agent_scheduler_snapshot;
use desktop_task_board::work_views::{BuiltinWorkView, SidebarWorkView};
use iced::Task;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskBoardSnapshotReadModelDto, AgentSchedulerWorkProjectSnapshotDto,
};

pub(super) fn open_detailed_task(
    app: &mut App,
    project_path: String,
    task_id: String,
) -> Task<Message> {
    if !std::path::Path::new(&project_path).is_dir() {
        return super::work_project_unavailable(app);
    }
    let board = &mut app.task_board;
    let Some(index) = board
        .work_project_snapshots
        .iter()
        .position(|project| project.directory == project_path)
    else {
        return Task::none();
    };

    // Keep the aggregate list populated while the new active project refreshes.
    let mut snapshots = std::mem::take(&mut board.work_project_snapshots);
    let selected = snapshots.remove(index);
    if let Some(directory) = app.navigation_tabs.project_path.clone() {
        let project_id = board.work_snapshot_project_id.clone().unwrap_or_default();
        let viewer_id = board.work_viewer_id.clone();
        let subscribed_task_ids = viewer_id
            .as_ref()
            .and_then(|viewer| board.work_subscriptions.get(viewer))
            .cloned()
            .unwrap_or_default();
        snapshots.push(WorkProjectSnapshot {
            project_id,
            name: None,
            settings: board.task_board_settings.clone(),
            tasks: std::mem::take(&mut board.task_board_tasks),
            task_parent_ids: std::mem::take(&mut board.task_parent_ids),
            read_model: AgentSchedulerTaskBoardSnapshotReadModelDto {
                viewer_id,
                project_progress: board.work_project_progress,
                labels: std::mem::take(&mut board.task_labels),
                releases: std::mem::take(&mut board.task_releases),
                modules: std::mem::take(&mut board.task_modules),
                properties: std::mem::take(&mut board.task_properties),
                ..Default::default()
            },
            read_task_ids: std::mem::take(&mut board.work_read_task_ids),
            viewed_at_ms: std::mem::take(&mut board.work_viewed_at_ms),
            personal_task_ids: board.personal_tasks.get(&directory).cloned().unwrap_or_default(),
            subscribed_task_ids,
            directory,
        });
    }
    snapshots.sort_by(|left, right| left.directory.cmp(&right.directory));
    let filter = std::mem::take(&mut board.work_filter);
    let all_tasks = SidebarWorkView::Builtin(BuiltinWorkView::AllTasks);
    let expanded = board.work_sidebar_view_expansion.get(&all_tasks).copied();
    let task_limit = board.work_sidebar_task_limits.get(&all_tasks).copied();
    let open_project = app.open_project_and_index(project_path.clone());
    let open_tab = super::open_tab(app, project_path.clone());

    let board = &mut app.task_board;
    board.work_project_snapshots = snapshots;
    board.task_board_tasks = selected.tasks;
    board.task_parent_ids = selected.task_parent_ids;
    board.task_board_settings.apply_workflow_snapshot(selected.settings.workflow_snapshot);
    board.task_labels = selected.read_model.labels;
    board.task_releases = selected.read_model.releases;
    board.task_modules = selected.read_model.modules;
    board.task_properties = selected.read_model.properties;
    board.work_project_progress = selected.read_model.project_progress;
    board.work_viewer_id = selected.read_model.viewer_id;
    board.work_snapshot_project_id = Some(selected.project_id);
    board.work_read_task_ids = selected.read_task_ids;
    board.work_viewed_at_ms = selected.viewed_at_ms;
    super::super::work_view_prefs::load_filter_draft(board, &filter);
    board.work_filter = filter;
    if let Some(expanded) = expanded {
        board.work_sidebar_view_expansion.insert(all_tasks.clone(), expanded);
    }
    if let Some(task_limit) = task_limit {
        board.work_sidebar_task_limits.insert(all_tasks, task_limit);
    }
    let detail = super::open_detailed_task(app, project_path, task_id, false);
    Task::batch([open_project, open_tab, detail])
}

pub(super) fn refresh(app: &mut App) -> Task<Message> {
    let board = &mut app.task_board;
    if app.navigation_tabs.screen != Screen::TaskBoard
        || board.work_project.is_some()
        || board.work_projects_request.is_some()
    {
        return Task::none();
    }
    let project_id =
        board.work_snapshot_project_id.as_deref().map(vw_api_transport::ProjectId::from);
    let generation = next_agent_scheduler_status_generation();
    let client = crate::app::config::gateway_client();
    board.work_projects_request = Some(generation);
    Task::perform(
        async move {
            let client = client?;
            gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                .agent_scheduler_work_tasks(project_id.as_ref())
                .await
        },
        move |result| TaskBoardMessage::WorkProjectSnapshotsLoaded { generation, result }.into(),
    )
}

pub(super) fn loaded(
    app: &mut App,
    generation: u64,
    result: Result<Vec<AgentSchedulerWorkProjectSnapshotDto>, String>,
) {
    let board = &mut app.task_board;
    if board.work_projects_request != Some(generation) {
        return;
    }
    board.work_projects_request = None;
    let Ok(projects) = result else {
        board.work_projects_load_failed = true;
        return;
    };
    let current_path = app.navigation_tabs.project_path.as_deref();
    let current_id = board.work_snapshot_project_id.as_deref();
    #[cfg(not(target_arch = "wasm32"))]
    let removed = app.workbench_projects.active_removed();
    let projects = projects
        .into_iter()
        .filter(|project| {
            #[cfg(not(target_arch = "wasm32"))]
            if removed.is_some_and(|paths| paths.contains(&project.directory)) {
                return false;
            }
            current_id != Some(project.project_id.as_ref())
                && current_path != Some(project.directory.as_str())
        })
        .collect::<Vec<_>>();
    board.work_projects_load_failed = projects.iter().any(|project| project.snapshot.is_none());
    let mut previous = std::mem::take(&mut board.work_project_snapshots)
        .into_iter()
        .map(|project| (project.project_id.clone(), project))
        .collect::<std::collections::HashMap<_, _>>();
    let mut projects = projects
        .into_iter()
        .map(|project| {
            let project_id = project.project_id.as_ref().to_owned();
            let mut settings = desktop_task_model::TaskBoardSettings::default();
            let (tasks, task_parent_ids, read_model) = match project.snapshot {
                Some(snapshot) => {
                    let mut read_model = snapshot.read_model;
                    settings.apply_workflow_snapshot(read_model.workflow.take());
                    let mut task_parent_ids = std::collections::HashMap::new();
                    let tasks = snapshot
                        .tasks
                        .iter()
                        .chain(&read_model.archived_tasks)
                        .map(|snapshot| {
                            let task = task_from_agent_scheduler_snapshot(snapshot);
                            if let Some(parent) = &snapshot.read_model.parent_task_id {
                                task_parent_ids.insert(task.id.clone(), parent.clone());
                            }
                            task
                        })
                        .collect();
                    read_model.archived_tasks.clear();
                    (tasks, task_parent_ids, read_model)
                }
                None => {
                    if let Some(mut cached) = previous.remove(&project_id) {
                        cached.name = project.name;
                        cached.directory = project.directory;
                        return cached;
                    }
                    Default::default()
                }
            };
            WorkProjectSnapshot {
                project_id,
                directory: project.directory,
                name: project.name,
                settings,
                tasks,
                task_parent_ids,
                read_model,
                read_task_ids: Default::default(),
                viewed_at_ms: Default::default(),
                personal_task_ids: Default::default(),
                subscribed_task_ids: Default::default(),
            }
        })
        .collect::<Vec<_>>();
    projects.sort_by(|left, right| left.directory.cmp(&right.directory));
    super::super::work_view_prefs::load_work_project_preferences(&mut projects);
    board.work_project_snapshots = projects;
}
