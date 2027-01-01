use std::collections::HashMap;

use desktop_chat_view::message_view::think::split_think;
use desktop_task_board::detail::{
    Event, Operation,
    reply::{CommentStream, StreamUpdate},
};
use iced::{Task, futures::SinkExt};
use vw_api_agent_scheduler::AgentSchedulerTaskAgentTurnStatus as Status;
use vw_gateway_client::GatewayChatStreamEvent;

use crate::app::message::{
    TaskBoardMessage,
    task_board::{
        next_agent_scheduler_status_generation, resolve_task_board_scheduler_scope_with_client,
    },
};
use crate::app::{App, Message};

fn scope_matches(app: &App) -> bool {
    let state = &app.task_board.detail;
    app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() == Some(state.project.as_str())
        && app
            .task_board
            .task_board_viewing_logs
            .as_ref()
            .is_some_and(|task| task.id == state.task_id)
}

pub(super) fn sync(app: &mut App) -> Task<Message> {
    if !scope_matches(app) {
        app.task_board.detail.reply_streams.clear();
        return Task::none();
    }
    let state = &mut app.task_board.detail;
    let Some(data) = &state.data else { return Task::none() };
    let account_generation = app.session_state.gateway_user_generation;
    let active: HashMap<_, _> = data
        .collaboration
        .comments
        .iter()
        .filter_map(|comment| {
            let turn = comment.agent_turn.as_ref()?;
            (!comment.deleted
                && !turn.session_id.is_empty()
                && matches!(turn.status, Status::Queued | Status::Running))
            .then_some((comment.id.as_str(), turn.session_id.as_str()))
        })
        .collect();
    state.reply_streams.retain(|id, stream| {
        stream.account_generation == account_generation
            && active.get(id.as_str()).copied() == Some(stream.session_id.as_str())
    });
    Task::batch(active.into_iter().filter_map(|(id, session)| {
        let stream = state.reply_streams.entry(id.to_owned()).or_insert_with(|| CommentStream {
            session_id: session.to_owned(),
            account_generation,
            ..Default::default()
        });
        (stream.connection.is_none() && !stream.terminal)
            .then(|| connect(state.project.clone(), state.task_id.clone(), id.to_owned(), stream))
    }))
}

fn connect(
    project: String,
    task_id: String,
    comment_id: String,
    stream: &mut CommentStream,
) -> Task<Message> {
    let client = crate::app::config::gateway_client();
    let session_id = stream.session_id.clone();
    let expected = stream.message_id.clone();
    let after = stream.cursor;
    let request = next_agent_scheduler_status_generation();
    let task = Task::run(
        iced::stream::channel(128, async move |mut send| {
            let mut terminal = false;
            if let Ok(client) = client
                && let Ok(scope) =
                    resolve_task_board_scheduler_scope_with_client(&client, &project).await
            {
                let scheduler =
                    gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone());
                let mut started = expected.is_some();
                let _ = scheduler
                    .agent_scheduler_task_session_stream(
                        &scope,
                        &task_id,
                        &session_id,
                        expected.as_deref().zip(after),
                        |cursor, event| {
                            let update = match event {
                                GatewayChatStreamEvent::Other(payload)
                                    if payload["type"] == "chat.started" =>
                                {
                                    let Some(id) = payload["message_id"].as_str() else {
                                        return false;
                                    };
                                    if let Some(expected) = &expected {
                                        return expected == id;
                                    }
                                    started = true;
                                    StreamUpdate::Started { cursor, message_id: id.to_owned() }
                                }
                                _ if after.is_some_and(|after| cursor <= after) => return true,
                                GatewayChatStreamEvent::Delta(text) if started => {
                                    StreamUpdate::Delta { cursor, text }
                                }
                                GatewayChatStreamEvent::Other(payload)
                                    if started
                                        && matches!(
                                            payload["type"].as_str(),
                                            Some(
                                                "chat.step_start"
                                                    | "chat.tool"
                                                    | "chat.tool_calls"
                                                    | "chat.post_tool_round"
                                                    | "chat.todo_continuation"
                                            )
                                        ) =>
                                {
                                    StreamUpdate::Step(cursor)
                                }
                                GatewayChatStreamEvent::Done { .. }
                                | GatewayChatStreamEvent::Error(_) => {
                                    terminal = true;
                                    return true;
                                }
                                _ => return true,
                            };
                            send.try_send(update).is_ok()
                        },
                    )
                    .await;
            }
            let _ = send.send(StreamUpdate::Closed { terminal }).await;
        }),
        move |update| {
            TaskBoardMessage::Detail(Event::ReplyStream {
                comment_id: comment_id.clone(),
                request,
                update,
            })
            .into()
        },
    );
    let (task, handle) = task.abortable();
    stream.request = request;
    stream.connection = Some(handle.abort_on_drop());
    task
}

pub(super) fn update(app: &mut App, id: &str, request: u64, update: StreamUpdate) -> Task<Message> {
    if !scope_matches(app) {
        app.task_board.detail.reply_streams.clear();
        return Task::none();
    }
    let state = &mut app.task_board.detail;
    let Some(stream) = state.reply_streams.get_mut(id).filter(|stream| {
        stream.request == request
            && stream.account_generation == app.session_state.gateway_user_generation
    }) else {
        return Task::none();
    };
    let cursor = match update {
        StreamUpdate::Closed { terminal } => {
            stream.connection = None;
            stream.terminal = terminal;
            return if terminal && state.request.is_none() {
                super::request(app, Operation::PollReplies, None)
            } else {
                Task::none()
            };
        }
        StreamUpdate::Started { cursor, message_id } => {
            stream.message_id = Some(message_id);
            cursor
        }
        StreamUpdate::Delta { cursor, text } => {
            stream.buffer.push_str(&text);
            stream.preview = split_think(&stream.buffer).1;
            cursor
        }
        StreamUpdate::Step(cursor) => {
            let thinking = split_think(&stream.buffer).2;
            stream.buffer.clear();
            if thinking {
                stream.buffer.push_str("<think>");
            }
            stream.preview.clear();
            cursor
        }
    };
    stream.cursor = Some(cursor);
    Task::none()
}
