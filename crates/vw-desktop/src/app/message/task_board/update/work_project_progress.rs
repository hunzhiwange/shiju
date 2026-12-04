use std::hash::{DefaultHasher, Hash, Hasher};

use desktop_task_board::work_views::WorkProjectSidebarSection;
use vw_api_agent_scheduler::AgentSchedulerProjectProgressHistory;

use super::{
    App, Message, Screen, TaskBoardMessage, next_agent_scheduler_status_generation,
    resolve_task_board_scheduler_scope, task_board_project_matches,
};

pub(super) fn load(app: &mut App, force: bool) -> iced::Task<Message> {
    if app.navigation_tabs.screen != Screen::TaskBoard {
        return iced::Task::none();
    }
    let Some(project_path) = app.navigation_tabs.project_path.clone() else {
        return iced::Task::none();
    };
    let board = &mut app.task_board;
    let Some(project) = board.work_project.as_mut().filter(|project| {
        project.sidebar_open
            && !project.collapsed_sidebar_sections.contains(&WorkProjectSidebarSection::Progress)
    }) else {
        return iced::Task::none();
    };
    let state = &mut project.progress;
    if state.pending.is_some() {
        return iced::Task::none();
    }
    let local_now = chrono::Local::now();
    let utc_offset_minutes = (local_now.offset().local_minus_utc() / 60) as i16;
    let workflow = board.task_board_settings.workflow();
    let mut revision = DefaultHasher::new();
    project_path.hash(&mut revision);
    local_now.date_naive().hash(&mut revision);
    utc_offset_minutes.hash(&mut revision);
    for task in &board.task_board_tasks {
        task.id.hash(&mut revision);
        task.status.hash(&mut revision);
        task.archived.hash(&mut revision);
        task.deleted.hash(&mut revision);
        workflow
            .as_ref()
            .and_then(|workflow| workflow.status_role(task.status))
            .hash(&mut revision);
    }
    let revision = revision.finish();
    if !force && state.revision == Some(revision) {
        return iced::Task::none();
    }
    let generation = next_agent_scheduler_status_generation();
    state.revision = Some(revision);
    state.pending = Some(generation);
    let load_path = project_path.clone();
    iced::Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&load_path).await?;
            let client = crate::app::config::gateway_client()?;
            gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                .agent_scheduler_project_progress(&scope, utc_offset_minutes)
                .await
        },
        move |result| {
            TaskBoardMessage::WorkProjectProgressLoaded {
                project_path: project_path.clone(),
                generation,
                result,
            }
            .into()
        },
    )
}

pub(super) fn loaded(
    app: &mut App,
    project_path: &str,
    generation: u64,
    result: Result<AgentSchedulerProjectProgressHistory, String>,
) -> iced::Task<Message> {
    if !task_board_project_matches(app, project_path) {
        return iced::Task::none();
    }
    let Some(state) = app.task_board.work_project.as_mut().map(|project| &mut project.progress)
    else {
        return iced::Task::none();
    };
    if state.pending != Some(generation) {
        return iced::Task::none();
    }
    state.pending = None;
    match result {
        Ok(history) => state.history = Some(Ok(history)),
        Err(error) => {
            tracing::debug!(%error, "load task board progress history failed");
            state.history = Some(Err(()));
        }
    }
    // Catch board changes that arrived while the gateway request was in flight.
    load(app, false)
}
