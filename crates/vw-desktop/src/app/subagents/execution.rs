//! Task log entries address persisted sessions without a parent chat.
use std::sync::Arc;

use desktop_task_board::execution_sessions::{Event as LogEvent, is_active};
use desktop_workspace::views::project::layout::subagents::Action;
use iced::{Element, Task};
use vw_api_agent_scheduler::AgentSchedulerTaskExecutionDto;
use vw_api_session::session::GatewaySessionMessagePageQuery;
use vw_gateway_client::{
    GatewayChatStreamEvent, GatewayChatStreamRequest, GatewayClient, GatewaySubagentStatus,
    GatewaySubagentSummary,
};

use super::{Detail, Event, ReplySource, Transcript, apply_history, message, pane, projected};
use crate::app::message::{ProjectMessage, TaskBoardMessage};
use crate::app::state::TaskBoardDetailTab;
use crate::app::{App, Message, Screen};

pub(super) struct Selection {
    pub(super) detail: Detail,
    run_id: String,
}

pub(crate) fn log_scope_matches(app: &App) -> bool {
    app.task_board.execution_sessions.scope.as_ref().is_some_and(|(project, task, account)| {
        app.navigation_tabs.project_path.as_ref() == Some(project)
            && app
                .task_board
                .task_board_viewing_logs
                .as_ref()
                .is_some_and(|current| &current.id == task)
            && app.session_state.gateway_user_generation == *account
    })
}

pub(super) fn current_run(app: &App) -> Option<&AgentSchedulerTaskExecutionDto> {
    if app.navigation_tabs.screen != Screen::TaskBoard
        || app.task_board.task_board_detail_tab != TaskBoardDetailTab::Logs
        || !log_scope_matches(app)
    {
        return None;
    }
    let selection = app.subagents.execution.as_ref()?;
    app.task_board
        .execution_sessions
        .runs
        .iter()
        .find(|run| run.run_id == selection.run_id && run.session_id == selection.detail.id)
}

pub(super) fn is_execution_detail(app: &App, detail: &Detail) -> bool {
    current_run(app).is_some_and(|run| run.session_id == detail.id)
}

pub(crate) fn chat_link(app: &App) -> Option<Message> {
    let run = current_run(app)?;
    let directory = run.directory.as_ref().filter(|directory| !directory.trim().is_empty())?;
    Some(Message::Project(ProjectMessage::OpenProjectSessionPressed(
        directory.clone(),
        run.session_id.clone(),
    )))
}

pub(crate) fn close(app: &mut App) {
    app.subagents.execution = None;
}

pub(crate) fn selected_run_id(app: &App) -> Option<&str> {
    app.subagents.execution.as_ref().map(|execution| execution.run_id.as_str())
}

pub(crate) fn open(app: &mut App, id: &str) -> Task<Message> {
    if app.task_board.task_board_detail_tab != TaskBoardDetailTab::Logs || !log_scope_matches(app) {
        return Task::none();
    }
    let Some(run) = app.task_board.execution_sessions.runs.iter().find(|run| run.run_id == id)
    else {
        return Task::none();
    };
    let mut detail = Detail::new(run.session_id.clone());
    let started_at_ms = u64::try_from(run.started_at_ms.0).ok();
    let title = app
        .task_board
        .task_board_viewing_logs
        .as_ref()
        .map(|task| task.description.clone())
        .unwrap_or_default();
    detail.summary.value = Some(GatewaySubagentSummary {
        session_id: run.session_id.clone(),
        plan_run: false,
        title,
        agent: None,
        task: None,
        status: status(run),
        initializing: false,
        created_at_ms: started_at_ms.unwrap_or_default(),
        updated_at_ms: started_at_ms.unwrap_or_default(),
        started_at_ms,
        finished_at_ms: None,
        turn: None,
        can_followup: false,
        can_interrupt: false,
    });
    app.subagents.composers.entry(detail.id.clone()).or_default();
    app.subagents.execution = Some(Selection { run_id: id.to_owned(), detail });
    refresh(app)
}

pub(crate) fn refresh(app: &mut App) -> Task<Message> {
    let Some(run) = current_run(app).cloned() else { return Task::none() };
    let request = app.subagents.next_request();
    let Some(selection) = &mut app.subagents.execution else { return Task::none() };
    if selection.detail.history.pending.is_some() {
        return Task::none();
    }
    if let Some(summary) = &mut selection.detail.summary.value {
        summary.status = status(&run);
        if is_active(&run) {
            summary.can_followup = false;
        }
    }
    if run.directory.is_none() {
        return Task::none();
    }
    selection.detail.history.pending = Some(request);
    let client = crate::app::gateway_client();
    Task::perform(
        async move {
            let Ok(client) = client else { return (None, None) };
            let client = gateway_session::GatewaySessionClient::new(client.transport().clone());
            let mut query =
                GatewaySessionMessagePageQuery { directory: run.directory, ..Default::default() };
            let agent = client
                .session_ui_summary(&run.session_id, query.directory.as_deref())
                .await
                .ok()
                .and_then(|summary| summary.agent_binding.map(|binding| binding.agent));
            let mut records = Vec::new();
            loop {
                let Ok(mut page) = client.session_message_page(&run.session_id, &query).await
                else {
                    return (None, agent);
                };
                records.append(&mut page.items);
                let Some(cursor) = page.next_cursor else { break };
                if query.cursor.as_ref() == Some(&cursor) {
                    return (None, agent);
                }
                query.cursor = Some(cursor);
            }
            records.sort_by_key(|record| record.seq_no);
            records.dedup_by_key(|record| record.seq_no);
            (Some(Arc::new(Transcript::from_records(records))), agent)
        },
        move |(history, agent)| message(Event::ExecutionHistoryLoaded(request, history, agent)),
    )
}

pub(super) fn history_loaded(
    app: &mut App,
    request: u64,
    history: Option<Arc<Transcript>>,
    agent: Option<String>,
) -> Task<Message> {
    let Some(run) = current_run(app) else { return Task::none() };
    let active = is_active(run);
    let detail = &mut app.subagents.execution.as_mut().expect("current execution").detail;
    if detail.history.pending != Some(request) {
        return Task::none();
    }
    let changed = apply_history(detail, request, history);
    if let Some(summary) = detail.summary.value.as_mut() {
        if agent.is_some() {
            summary.agent = agent;
        }
        summary.can_followup =
            !active && detail.history.value.as_ref().is_some_and(|history| !history.is_empty());
    }
    if changed && detail.follow_latest {
        iced::widget::operation::snap_to(
            detail.scroll.clone(),
            iced::widget::scrollable::RelativeOffset::END,
        )
    } else {
        Task::none()
    }
}

pub(super) fn after_reply(app: &mut App) -> Task<Message> {
    if let Some(selection) = &mut app.subagents.execution {
        selection.detail.history.pending = None;
        selection.detail.follow_latest = true;
    }
    refresh(app)
}

pub(super) fn send_reply(
    run: AgentSchedulerTaskExecutionDto,
    request: u64,
    prompt: String,
) -> Task<Message> {
    let client = crate::app::gateway_client();
    let session = run.session_id;
    let body = GatewayChatStreamRequest {
        session_id: Some(session.clone().into()),
        messages: vec![serde_json::json!({"role": "user", "content": prompt})],
        ..Default::default()
    };
    Task::perform(
        async move {
            let mut completed = false;
            if let Ok(client) = client {
                let result = GatewayClient::stream_chat(
                    client.endpoint(),
                    run.directory.as_deref(),
                    &body,
                    |event| {
                        match event {
                            GatewayChatStreamEvent::Done { .. } => completed = true,
                            GatewayChatStreamEvent::Error(_) => return false,
                            _ => {}
                        }
                        true
                    },
                )
                .await;
                completed &= result.is_ok();
            }
            (session, completed)
        },
        move |(session, success)| {
            message(Event::ComposerFinished(request, session, success, ReplySource::Execution))
        },
    )
}

pub(crate) fn view(app: &App) -> Option<Element<'_, Message>> {
    let run = current_run(app)?;
    let detail = &app.subagents.execution.as_ref()?.detail;
    let summary = detail.summary.value.as_ref()?;
    let entry = projected(summary, crate::app::time::now_ms());
    Some(pane::conversation(
        app,
        detail,
        entry,
        run.model.as_deref(),
        None,
        |action| match action {
            Action::Back => TaskBoardMessage::ExecutionSessions(LogEvent::Back).into(),
            Action::Open(_) => Message::None,
        },
    ))
}

fn status(run: &AgentSchedulerTaskExecutionDto) -> GatewaySubagentStatus {
    match run.stage.as_str() {
        "planning" => GatewaySubagentStatus::Queued,
        "running" => GatewaySubagentStatus::Running,
        "succeeded" => GatewaySubagentStatus::Succeeded,
        "failed" => GatewaySubagentStatus::Failed,
        "canceled" => GatewaySubagentStatus::Cancelled,
        _ => GatewaySubagentStatus::Unknown,
    }
}
