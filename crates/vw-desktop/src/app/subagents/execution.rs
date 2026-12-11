//! Task log entries address live and persisted sessions without a parent chat.
use std::{sync::Arc, time::Duration};

use desktop_task_board::detail::ActivityTab;
use desktop_task_board::execution_sessions::{Event as LogEvent, is_active};
use desktop_workspace::views::project::layout::subagents::{Action, Status};
use iced::futures::{SinkExt, StreamExt, channel::mpsc, future::join};
use iced::widget::Id;
use iced::{Element, Task};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskAgentTurnStatus as CommentStatus, AgentSchedulerTaskExecutionDto,
};
use vw_api_session::session::GatewaySessionMessagePageQuery;
use vw_gateway_client::{
    GatewayChatStreamEvent, GatewayChatStreamRequest, GatewayClient, GatewaySubagentStatus,
    GatewaySubagentSummary,
};

use super::{Detail, Event, ReplySource, Transcript, apply_history, live, message, pane, projected};
use crate::app::message::task_board::resolve_task_board_scheduler_scope_with_client;
use crate::app::message::{ProjectMessage, TaskBoardMessage, after};
use crate::app::state::TaskBoardDetailTab;
use crate::app::{App, Message, Screen};

pub(super) struct Selection {
    pub(super) detail: Detail,
    source: Source,
    scope: (String, String, u64),
    observer: Option<(u64, iced::task::Handle)>,
    reply_request: Option<u64>,
}

const OBSERVED_TURN: u64 = 0;

enum Source {
    Task(String),
    Comment(String),
}

pub(super) struct Run<'a> {
    pub(super) session_id: &'a str,
    pub(super) directory: Option<&'a str>,
    title: &'a str,
    model: Option<&'a str>,
    started_at_ms: Option<u64>,
    status: GatewaySubagentStatus,
    initializing: bool,
}

impl Run<'_> {
    pub(super) fn is_active(&self) -> bool {
        self.initializing
            || matches!(self.status, GatewaySubagentStatus::Queued | GatewaySubagentStatus::Running)
    }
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

pub(crate) fn active_runs_visible(app: &App) -> bool {
    let board = &app.task_board;
    app.navigation_tabs.screen == Screen::TaskBoard
        && !app.navigation_panels.show_system_settings
        && !board.task_board_create_modal_open
        && !board.task_board_settings_modal_open
        && !board.task_board_worktree_pixel_office
        && (board.task_board_detail_tab == TaskBoardDetailTab::Logs
            || matches!(
                board.detail.activity_tab,
                ActivityTab::All | ActivityTab::Activity | ActivityTab::WorkLog | ActivityTab::Changes
            ))
        && log_scope_matches(app)
        && board.execution_sessions.runs.iter().any(is_active)
}

pub(super) fn current_run(app: &App) -> Option<Run<'_>> {
    if app.navigation_tabs.screen != Screen::TaskBoard
        || app.task_board.task_board_detail_tab != TaskBoardDetailTab::Logs
    {
        return None;
    }
    let selection = app.subagents.execution.as_ref()?;
    let (project, task, account) = &selection.scope;
    if app.navigation_tabs.project_path.as_ref() != Some(project)
        || app.task_board.task_board_viewing_logs.as_ref()?.id != *task
        || app.session_state.gateway_user_generation != *account
    {
        return None;
    }
    run(app, &selection.source).filter(|run| run.session_id == selection.detail.id)
}

pub(super) fn is_execution_detail(app: &App, detail: &Detail) -> bool {
    current_run(app).is_some_and(|run| run.session_id == detail.id)
}

pub(crate) fn is_open(app: &App) -> bool {
    current_run(app).is_some()
}

pub(crate) fn is_streaming(app: &App) -> bool {
    is_open(app)
        && app
            .subagents
            .execution
            .as_ref()
            .is_some_and(|selection| selection.detail.has_live_projection())
}

pub(crate) fn chat_link(app: &App) -> Option<Message> {
    let run = current_run(app)?;
    Some(Message::Project(ProjectMessage::OpenProjectSessionPressed(
        run.directory?.to_owned(),
        run.session_id.to_owned(),
    )))
}

pub(crate) fn close(app: &mut App) {
    app.subagents.execution = None;
}

pub(crate) fn selected_task_run_id(app: &App) -> Option<&str> {
    match &app.subagents.execution.as_ref()?.source {
        Source::Task(id) => Some(id),
        Source::Comment(_) => None,
    }
}

pub(crate) fn open(app: &mut App, id: &str) -> Task<Message> {
    open_source(app, Source::Task(id.to_owned()))
}

pub(crate) fn open_comment(app: &mut App, id: String) -> Task<Message> {
    open_source(app, Source::Comment(id))
}

fn open_source(app: &mut App, source: Source) -> Task<Message> {
    if app.navigation_tabs.screen != Screen::TaskBoard
        || app.task_board.task_board_detail_tab != TaskBoardDetailTab::Logs
    {
        return Task::none();
    }
    let (Some(project), Some(task), Some(run)) = (
        &app.navigation_tabs.project_path,
        &app.task_board.task_board_viewing_logs,
        run(app, &source),
    ) else {
        return Task::none();
    };
    let scope = (project.clone(), task.id.clone(), app.session_state.gateway_user_generation);
    let mut detail = Detail::new(run.session_id.to_owned());
    detail.summary.value = Some(GatewaySubagentSummary {
        session_id: detail.id.clone(),
        plan_run: false,
        title: run.title.to_owned(),
        agent: None,
        task: None,
        status: run.status,
        initializing: run.initializing,
        created_at_ms: run.started_at_ms.unwrap_or_default(),
        updated_at_ms: run.started_at_ms.unwrap_or_default(),
        started_at_ms: run.started_at_ms,
        finished_at_ms: None,
        turn: None,
        can_followup: false,
        can_interrupt: false,
    });
    app.subagents.composers.entry(detail.id.clone()).or_default();
    app.subagents.execution = Some(Selection {
        detail,
        source,
        scope,
        observer: None,
        reply_request: None,
    });
    refresh_with_stream(app)
}

fn run<'a>(app: &'a App, source: &Source) -> Option<Run<'a>> {
    let board = &app.task_board;
    let task = board.task_board_viewing_logs.as_ref()?;
    match source {
        Source::Task(id) => {
            if !log_scope_matches(app) {
                return None;
            }
            let run = board.execution_sessions.runs.iter().find(|run| run.run_id == *id)?;
            Some(Run {
                session_id: &run.session_id,
                directory: run.directory.as_deref().filter(|directory| !directory.trim().is_empty()),
                title: &task.description,
                model: run.model.as_deref(),
                started_at_ms: u64::try_from(run.started_at_ms.0).ok(),
                status: status(run),
                initializing: run.stage == "planning",
            })
        }
        Source::Comment(id) => {
            let detail = &board.detail;
            if detail.task_id != task.id
                || app.navigation_tabs.project_path.as_deref() != Some(detail.project.as_str())
            {
                return None;
            }
            let comment = detail.comment(id).filter(|comment| !comment.deleted)?;
            let turn = comment.agent_turn.as_ref()?;
            let status = match turn.status {
                CommentStatus::Queued => GatewaySubagentStatus::Queued,
                CommentStatus::Running => GatewaySubagentStatus::Running,
                CommentStatus::Completed => GatewaySubagentStatus::Succeeded,
                CommentStatus::Stopped => GatewaySubagentStatus::Cancelled,
                CommentStatus::Failed => GatewaySubagentStatus::Failed,
            };
            let started_at_ms = turn.execution.as_ref().and_then(|execution| execution.started_at_ms);
            Some(Run {
                session_id: &turn.session_id,
                directory: Some(&detail.project),
                title: if comment.body.trim().is_empty() {
                    &task.description
                } else {
                    comment.body.trim()
                },
                model: turn.execution.as_ref().and_then(|execution| execution.model.as_deref()),
                started_at_ms: started_at_ms.and_then(|time| u64::try_from(time.0).ok()),
                status,
                initializing: false,
            })
        }
    }
}

pub(crate) fn refresh(app: &mut App) -> Task<Message> {
    let Some(run) = current_run(app) else { return Task::none() };
    let active = run.is_active();
    let status = run.status;
    let initializing = run.initializing;
    let session_id = run.session_id.to_owned();
    let directory = run.directory.map(str::to_owned);
    let request = app.subagents.next_request();
    let Some(selection) = &mut app.subagents.execution else { return Task::none() };
    if let Some(summary) = &mut selection.detail.summary.value {
        if !active && super::projected_status(summary).is_active() {
            selection.detail.history.pending = None;
        }
        summary.status = status;
        summary.initializing = initializing;
        if active {
            summary.can_followup = false;
        }
    }
    if selection.detail.history.pending.is_some() || directory.is_none() {
        return Task::none();
    }
    selection.detail.history.pending = Some(request);
    let client = crate::app::gateway_client();
    Task::perform(
        async move {
            let Ok(client) = client else { return (None, None) };
            let client = gateway_session::GatewaySessionClient::new(client.transport().clone());
            let mut query = GatewaySessionMessagePageQuery { directory, ..Default::default() };
            let agent = client
                .session_ui_summary(&session_id, query.directory.as_deref())
                .await
                .ok()
                .and_then(|summary| summary.agent_binding.map(|binding| binding.agent));
            let mut records = Vec::new();
            loop {
                let Ok(mut page) = client.session_message_page(&session_id, &query).await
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

pub(crate) fn refresh_with_stream(app: &mut App) -> Task<Message> {
    Task::batch([refresh(app), subscribe(app)])
}

pub(crate) fn refresh_initial_history(app: &mut App) -> Task<Message> {
    if selected_task_run_id(app).is_some()
        && current_run(app).is_some_and(|run| run.is_active())
        && app.subagents.execution.as_ref().is_some_and(|selection| {
            selection.detail.displayed_history().is_none_or(Transcript::is_empty)
        })
    {
        return refresh(app);
    }
    Task::none()
}

pub(crate) fn refresh_comment(app: &mut App) -> Task<Message> {
    if app.subagents.execution.as_ref().is_some_and(|selection| {
        matches!(&selection.source, Source::Comment(_))
    }) {
        return refresh(app);
    }
    Task::none()
}

pub(super) fn history_loaded(
    app: &mut App,
    request: u64,
    history: Option<Arc<Transcript>>,
    agent: Option<String>,
) -> Task<Message> {
    let Some(run) = current_run(app) else { return Task::none() };
    let active = run.is_active();
    let detail = &mut app.subagents.execution.as_mut().expect("current execution").detail;
    if detail.history.pending != Some(request) {
        return Task::none();
    }
    let changed = apply_history(detail, request, history);
    let streaming = detail.has_live_projection();
    if let Some(summary) = detail.summary.value.as_mut() {
        if agent.is_some() {
            summary.agent = agent;
        }
        summary.can_followup = !active
            && !streaming
            && detail.history.value.as_ref().is_some_and(|history| !history.is_empty());
    }
    if changed { snap(detail) } else { Task::none() }
}

fn subscribe(app: &mut App) -> Task<Message> {
    let Some(run) = current_run(app) else { return Task::none() };
    let selection = app.subagents.execution.as_ref().expect("current execution");
    if selection.observer.is_some() || selection.reply_request.is_some() {
        return Task::none();
    }
    let session = run.session_id.to_owned();
    let (project, task_id, _) = selection.scope.clone();
    let id = selection.detail.scroll.clone();
    let resume = selection.detail.live.resume(OBSERVED_TURN);
    let request = app.subagents.next_request();
    let client = crate::app::gateway_client();
    let task = Task::run(
        iced::stream::channel(128, async move |mut send| {
            let mut terminal = false;
            if let Ok(client) = client
                && let Ok(scope) =
                    resolve_task_board_scheduler_scope_with_client(&client, &project).await
            {
                let scheduler =
                    gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone());
                let _ = scheduler
                    .agent_scheduler_task_session_stream(
                        &scope,
                        &task_id,
                        &session,
                        resume.as_ref().map(|(id, cursor)| (id.as_str(), *cursor)),
                        |cursor, event| {
                            let done = matches!(
                                event,
                                GatewayChatStreamEvent::Done { .. } | GatewayChatStreamEvent::Error(_)
                            );
                            let delivered =
                                send.try_send(live::Action::Frame(cursor, event)).is_ok();
                            terminal = done && delivered;
                            delivered && !done
                        },
                    )
                    .await;
            }
            let _ = send.send(live::Action::Closed { terminal }).await;
        }),
        move |action| live_message(id.clone(), request, action),
    );
    let (task, handle) = task.abortable();
    app.subagents.execution.as_mut().expect("current execution").observer =
        Some((request, handle.abort_on_drop()));
    task
}

pub(super) fn update_live(
    app: &mut App,
    id: Id,
    request: u64,
    action: live::Action,
) -> Task<Message> {
    let Some(run) = current_run(app) else { return Task::none() };
    let active = run.is_active();
    let replying = app.subagents.composers.get(run.session_id).is_some_and(|state| state.is_sending());
    let Some(selection) =
        app.subagents.execution.as_mut().filter(|selection| selection.detail.scroll == id)
    else {
        return Task::none();
    };
    if matches!(action, live::Action::Reconnect) {
        return if active || replying || selection.detail.has_live_projection() {
            subscribe(app)
        } else {
            Task::none()
        };
    }
    let direct_reply = selection.reply_request == Some(request);
    let turn = if direct_reply {
        request
    } else if selection.observer.as_ref().is_some_and(|(id, _)| *id == request) {
        OBSERVED_TURN
    } else {
        return Task::none();
    };
    let detail = &mut selection.detail;
    let now = crate::app::time::now_ms();
    match action {
        live::Action::Frame(cursor, event) => match live::apply_frame(detail, turn, cursor, event, now) {
            live::Effect::Unchanged => Task::none(),
            live::Effect::Changed => snap(detail),
            live::Effect::ScheduleFlush => {
                live::schedule_flush(detail, live_message(id, request, live::Action::Flush))
            }
            live::Effect::Started => {
                if let Some(summary) = &mut detail.summary.value {
                    summary.can_followup = false;
                }
                snap(detail)
            }
            live::Effect::Finished if direct_reply => snap(detail),
            live::Effect::Finished => {
                detail.history.pending = None;
                let scroll = snap(detail);
                Task::batch([scroll, refresh(app)])
            }
        },
        live::Action::Flush if live::flush(detail, turn, now) => snap(detail),
        live::Action::Flush => Task::none(),
        live::Action::Closed { terminal } => {
            selection.observer = None;
            let scroll = if live::flush(detail, turn, now) { snap(detail) } else { Task::none() };
            let interrupted = !terminal && detail.has_live_projection();
            if active || replying || interrupted {
                let retry = after(
                    Duration::from_millis(700),
                    live_message(id, request, live::Action::Reconnect),
                );
                let history = if interrupted { refresh(app) } else { Task::none() };
                Task::batch([scroll, retry, history])
            } else {
                scroll
            }
        }
        live::Action::Reconnect => unreachable!("reconnect handled before reducing events"),
    }
}

fn live_message(id: Id, request: u64, action: live::Action) -> Message {
    message(Event::ExecutionLive(id, request, action))
}

fn snap(detail: &Detail) -> Task<Message> {
    if detail.follow_latest {
        iced::widget::operation::snap_to(
            detail.scroll.clone(),
            iced::widget::scrollable::RelativeOffset::END,
        )
    } else {
        Task::none()
    }
}

pub(super) fn after_reply(app: &mut App, request: u64, success: bool) -> Task<Message> {
    if let Some(selection) = &mut app.subagents.execution {
        selection.detail.history.pending = None;
        if selection.reply_request == Some(request) {
            selection.reply_request = None;
            if !success {
                live::finish_incomplete(&mut selection.detail, request, crate::app::time::now_ms());
            }
        }
    }
    let history = refresh(app);
    if success { history } else { Task::batch([history, subscribe(app)]) }
}

enum ReplyUpdate {
    Frame(u64, GatewayChatStreamEvent),
    Finished(bool),
}

pub(super) fn send_reply(
    app: &mut App,
    session: String,
    directory: Option<String>,
    request: u64,
    prompt: String,
) -> Task<Message> {
    let Some(selection) = &mut app.subagents.execution else { return Task::none() };
    selection.observer = None;
    selection.reply_request = Some(request);
    selection.detail.follow_latest = true;
    let id = selection.detail.scroll.clone();
    let client = crate::app::gateway_client();
    let body = GatewayChatStreamRequest {
        session_id: Some(session.clone().into()),
        messages: vec![serde_json::json!({"role": "user", "content": prompt})],
        ..Default::default()
    };
    Task::run(
        iced::stream::channel(128, async move |mut send| {
            let (frames, mut incoming) = mpsc::unbounded();
            let submit = async move {
                let Ok(client) = client else { return false };
                let mut completed = false;
                let mut cursor = 0;
                let result = GatewayClient::stream_chat(
                    client.endpoint(),
                    directory.as_deref(),
                    &body,
                    |event| {
                        completed = matches!(event, GatewayChatStreamEvent::Done { .. });
                        cursor += 1;
                        frames.unbounded_send(ReplyUpdate::Frame(cursor, event)).is_ok()
                    },
                )
                .await;
                completed && result.is_ok()
            };
            let forward = async {
                while let Some(frame) = incoming.next().await {
                    if send.send(frame).await.is_err() {
                        break;
                    }
                }
            };
            let (success, ()) = join(submit, forward).await;
            let _ = send.send(ReplyUpdate::Finished(success)).await;
        }),
        move |event| match event {
            ReplyUpdate::Frame(cursor, event) => {
                live_message(id.clone(), request, live::Action::Frame(cursor, event))
            }
            ReplyUpdate::Finished(success) => message(Event::ComposerFinished(
                request,
                session.clone(),
                success,
                ReplySource::Execution,
            )),
        },
    )
}

pub(crate) fn view(app: &App) -> Option<Element<'_, Message>> {
    let run = current_run(app)?;
    let detail = &app.subagents.execution.as_ref()?.detail;
    let summary = detail.summary.value.as_ref()?;
    let mut entry = projected(summary, crate::app::time::now_ms());
    if detail.has_live_projection() {
        entry.status = Status::Running;
    }
    Some(pane::conversation(
        app,
        detail,
        entry,
        run.model,
        None,
        |action| match action {
            Action::Back => TaskBoardMessage::ExecutionSessions(LogEvent::Back).into(),
            Action::Open(_) => Message::None,
        },
    ))
}

fn status(run: &AgentSchedulerTaskExecutionDto) -> GatewaySubagentStatus {
    match run.stage.as_str() {
        "running" => GatewaySubagentStatus::Running,
        "succeeded" => GatewaySubagentStatus::Succeeded,
        "failed" => GatewaySubagentStatus::Failed,
        "canceled" => GatewaySubagentStatus::Cancelled,
        _ => GatewaySubagentStatus::Unknown,
    }
}
