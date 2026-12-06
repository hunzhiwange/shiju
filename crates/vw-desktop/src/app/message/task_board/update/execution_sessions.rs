use desktop_task_board::execution_sessions::Event;
use iced::Task;
use vw_api_agent_scheduler::AgentSchedulerTaskLogsResponse;

use crate::app::message::TaskBoardMessage;
use crate::app::state::TaskBoardDetailTab;
use crate::app::subagents::execution;
use crate::app::{App, Message, Screen};

pub(super) fn sync(
    app: &mut App,
    project: &str,
    responses: &mut [AgentSchedulerTaskLogsResponse],
) -> Task<Message> {
    let Some(task) = &app.task_board.task_board_viewing_logs else { return Task::none() };
    let Some(response) =
        responses.iter_mut().find(|response| response.task_id.as_ref() == task.id.as_str())
    else {
        return Task::none();
    };
    let scope = (project.to_owned(), task.id.clone(), app.session_state.gateway_user_generation);
    if app.task_board.execution_sessions.scope.as_ref() != Some(&scope) {
        execution::close(app);
        app.task_board.execution_sessions.scope = Some(scope);
    }
    let reload = execution::selected_run_id(app).is_some_and(|id| {
        let old = app.task_board.execution_sessions.runs.iter().find(|run| run.run_id == id);
        let new = response.executions.iter().find(|run| run.run_id == id);
        old != new
    });
    app.task_board.execution_sessions.runs = std::mem::take(&mut response.executions);
    if execution::selected_run_id(app).is_some_and(|id| {
        !app.task_board.execution_sessions.runs.iter().any(|run| run.run_id == id)
    }) {
        execution::close(app);
        return Task::none();
    }
    if reload { execution::refresh(app) } else { Task::none() }
}

pub(super) fn update(app: &mut App, event: Event) -> Task<Message> {
    if app.navigation_tabs.screen != Screen::TaskBoard {
        return Task::none();
    }
    match event {
        Event::OpenFromHistory { task_id, run_id } => {
            if !execution::log_scope_matches(app)
                || !app.task_board.task_board_viewing_logs.as_ref().is_some_and(|task| task.id == task_id)
                || !app.task_board.execution_sessions.runs.iter().any(|run| run.run_id == run_id)
            {
                return Task::none();
            }
            let show = super::update(app, TaskBoardMessage::SelectDetailTab(TaskBoardDetailTab::Logs));
            Task::batch([show, execution::open(app, &run_id)])
        }
        _ if app.task_board.task_board_detail_tab != TaskBoardDetailTab::Logs => Task::none(),
        Event::Open(run_id) => execution::open(app, &run_id),
        Event::Back => {
            execution::close(app);
            Task::none()
        }
        Event::Refresh
            if execution::log_scope_matches(app) && execution::selected_run_id(app).is_some() =>
        {
            execution::refresh(app)
        }
        Event::Refresh => {
            match (&app.navigation_tabs.project_path, &app.task_board.task_board_viewing_logs) {
                (Some(project), Some(task)) => super::sync_agent_scheduler_logs_for_project_path(
                    project.clone(),
                    task.id.clone(),
                ),
                _ => Task::none(),
            }
        }
    }
}
