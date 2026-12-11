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
    generation: u64,
    responses: &mut [AgentSchedulerTaskLogsResponse],
) -> Task<Message> {
    if generation < app.task_board.execution_sessions.generation {
        return Task::none();
    }
    let Some(task) = &app.task_board.task_board_viewing_logs else { return Task::none() };
    let Some(response) =
        responses.iter_mut().find(|response| response.task_id.as_ref() == task.id.as_str())
    else {
        return Task::none();
    };
    let scope = (project.to_owned(), task.id.clone(), app.session_state.gateway_user_generation);
    if app.task_board.execution_sessions.scope.as_ref() != Some(&scope) {
        if execution::selected_task_run_id(app).is_some() {
            execution::close(app);
        }
        app.task_board.execution_sessions.scope = Some(scope);
        app.task_board.execution_sessions.log_cursor = None;
        app.task_board.execution_sessions.pending_poll = None;
    }
    let state = &mut app.task_board.execution_sessions;
    state.generation = generation;
    let cursor = state.log_cursor;
    state.log_cursor = cursor.into_iter().chain(response.logs.iter().map(|log| log.seq_no)).max();
    let reload = execution::selected_task_run_id(app).is_some_and(|id| {
        let old = app.task_board.execution_sessions.runs.iter().find(|run| run.run_id == id);
        let new = response.executions.iter().find(|run| run.run_id == id);
        old != new
    });
    app.task_board.execution_sessions.runs = std::mem::take(&mut response.executions);
    let activity = super::detail_update::sync_activity(app, project, &response.logs, cursor);
    let run = if execution::selected_task_run_id(app).is_some_and(|id| {
        !app.task_board.execution_sessions.runs.iter().any(|run| run.run_id == id)
    }) {
        execution::close(app);
        Task::none()
    } else if reload {
        execution::refresh(app)
    } else {
        Task::none()
    };
    Task::batch([activity, run])
}

pub(super) fn update(app: &mut App, event: Event) -> Task<Message> {
    match event {
        Event::PollLoaded { generation, result } => {
            let state = &mut app.task_board.execution_sessions;
            if state.pending_poll != Some(generation) {
                return Task::none();
            }
            state.pending_poll = None;
            if app.navigation_tabs.screen != Screen::TaskBoard
                || !execution::log_scope_matches(app)
                || generation < app.task_board.task_board_workflow_generation
            {
                return Task::none();
            }
            let Ok(mut logs) = result else { return Task::none() };
            let Some(project) = app.navigation_tabs.project_path.clone() else { return Task::none() };
            let update = sync(app, &project, generation, &mut logs);
            let _ = super::apply_agent_scheduler_logs(app, logs);
            Task::batch([update, execution::refresh_initial_history(app)])
        }
        _ if app.navigation_tabs.screen != Screen::TaskBoard => Task::none(),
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
        Event::Poll if execution::active_runs_visible(app) => {
            let state = &mut app.task_board.execution_sessions;
            let Some((project, task_id, _)) = &state.scope else { return Task::none() };
            if state.pending_poll.is_some() {
                return Task::none();
            }
            let generation = super::next_agent_scheduler_status_generation();
            let load = super::load_agent_scheduler_logs_for_project_path(project.clone(), task_id.clone());
            state.pending_poll = Some(generation);
            Task::perform(load, move |result| {
                TaskBoardMessage::ExecutionSessions(Event::PollLoaded { generation, result }).into()
            })
        }
        Event::Poll => Task::none(),
        _ if app.task_board.task_board_detail_tab != TaskBoardDetailTab::Logs => Task::none(),
        Event::Open(run_id) => execution::open(app, &run_id),
        Event::Back => {
            execution::close(app);
            Task::none()
        }
        Event::Refresh if execution::is_open(app) => execution::refresh_with_stream(app),
        Event::Refresh
            if app.task_board.detail.data.is_some() && !app.task_board.detail.write_pending() =>
        {
            super::detail_update::update(app, desktop_task_board::detail::Event::Reload)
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
