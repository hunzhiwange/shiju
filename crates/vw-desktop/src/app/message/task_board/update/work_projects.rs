use super::next_agent_scheduler_status_generation;
use crate::app::{App, Message, Screen};
use desktop_task_board::message::TaskBoardMessage;
use desktop_task_board::state::WorkProjectSnapshot;
use desktop_task_board::update::projection::task_from_agent_scheduler_snapshot;
use iced::Task;
use vw_api_agent_scheduler::AgentSchedulerWorkProjectSnapshotDto;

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
