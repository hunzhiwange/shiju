//! A right-pane subscription to the normal chat event stream.
use desktop_session::message::chat::{
    processing_timing::complete_tail_assistant_processing,
    stream::{stream_events, stream_events::DeltaEffect, tail::StreamTailState},
};
use gateway_chat_stream::{
    GatewayChatStreamEvent, GatewayModelRecoveryEvent, GatewayTypedChatStreamEvent,
    normalize_chat_stream_event, normalize_chat_tool_event,
};
use iced::{Task, futures::SinkExt, widget::Id};
use session_ui_types::ChatMessage;

use super::{Detail, Event, message};
use crate::app::{App, Message};

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;

#[derive(Clone)]
pub enum Action {
    Frame(u64, GatewayChatStreamEvent),
    Closed { terminal: bool },
    Reconnect,
    Flush,
}

#[derive(Default)]
pub(super) struct State {
    connection: Option<(u64, iced::task::Handle)>,
    pub(super) turn: Option<Turn>,
    pending_delta: String,
    flush_scheduled: bool,
}

pub(super) enum Effect {
    Unchanged,
    Changed,
    Started,
    Finished,
    ScheduleFlush,
}

impl State {
    pub(super) fn resume(&self, turn: u64) -> Option<(String, u64)> {
        let live = self.turn.as_ref().filter(|live| live.number == turn)?;
        Some((live.assistant_id()?.to_owned(), live.cursor))
    }
}

#[derive(serde::Deserialize)]
struct Started {
    message_id: String,
    parent_message_id: String,
    preview_id: Option<String>,
    query: String,
    model: Option<String>,
    started_ms: u64,
}

pub(super) struct Turn {
    number: u64,
    cursor: u64,
    pub(super) preview_id: Option<String>,
    pub(super) messages: Vec<ChatMessage>,
    pub(super) ids: Vec<Option<String>>,
    pub(super) finished: bool,
    pub(super) recovery: Option<GatewayModelRecoveryEvent>,
    tail: StreamTailState,
}

impl Turn {
    fn new(number: u64, cursor: u64, started: Started) -> Self {
        let mut messages = Vec::new();
        let mut ids = Vec::new();
        desktop_session::message::chat::session::append_request_messages(
            &mut messages,
            &mut ids,
            &started.query,
            started.model,
            started.started_ms,
        );
        stream_events::apply_stream_done_message_ids(
            &messages,
            &mut ids,
            Some(started.message_id),
            Some(started.parent_message_id),
        );
        Self {
            number,
            cursor,
            preview_id: started.preview_id,
            messages,
            ids,
            finished: false,
            recovery: None,
            tail: StreamTailState::default(),
        }
    }

    pub(super) fn assistant_id(&self) -> Option<&str> {
        self.ids.last().and_then(|id| id.as_deref())
    }

    fn apply_other(&mut self, event: GatewayChatStreamEvent, now: u64) {
        if let GatewayChatStreamEvent::Other(payload) = &event
            && let Some(tool) = normalize_chat_tool_event(payload)
        {
            stream_events::apply_tool_blocks(
                &mut self.messages,
                &mut self.ids,
                &mut self.tail,
                vec![tool.legacy_delta()],
            );
            return;
        }
        let Some(assistant) = self.messages.last_mut() else { return };
        match normalize_chat_stream_event(event) {
            GatewayTypedChatStreamEvent::ModelRecovery(recovery) => self.recovery = Some(recovery),
            GatewayTypedChatStreamEvent::ContextLoaded { paths } => {
                stream_events::apply_tool_blocks(
                    &mut self.messages,
                    &mut self.ids,
                    &mut self.tail,
                    stream_events::instruction_read_tool_blocks(paths),
                );
            }
            GatewayTypedChatStreamEvent::StepStart(step) => {
                if let Some(model) = step.model {
                    assistant.model = Some(model);
                }
            }
            GatewayTypedChatStreamEvent::StepFinish(step) => {
                if let Some(model) = step.model {
                    assistant.model = Some(model);
                }
            }
            GatewayTypedChatStreamEvent::Error(error) => {
                if assistant.content.is_empty() && error != "cancelled" {
                    assistant.content = stream_events::display_stream_error(error);
                }
                self.finish(now);
            }
            GatewayTypedChatStreamEvent::Done { .. } => self.finish(now),
            _ => {}
        }
    }

    fn finish(&mut self, now: u64) {
        self.finished = true;
        if let Some(assistant) = self.messages.last_mut() {
            for think in &mut assistant.think_timing {
                if think.end_ms.is_none() {
                    think.end_ms = Some(now);
                }
            }
            if let Some(started_ms) =
                assistant.processing_timing.as_ref().map(|timing| timing.started_ms)
            {
                complete_tail_assistant_processing(
                    &mut self.messages,
                    now,
                    now.saturating_sub(started_ms),
                    0,
                );
            }
        }
    }
}

pub(super) fn subscribe(app: &mut App) -> Task<Message> {
    if !super::detail_visible(app) {
        return Task::none();
    }
    let Some(detail) = app.subagents.selected.as_mut() else { return Task::none() };
    let Some(summary) = detail.summary.value.as_ref() else { return Task::none() };
    let active = matches!(
        summary.status,
        vw_gateway_client::GatewaySubagentStatus::Queued
            | vw_gateway_client::GatewaySubagentStatus::Running
    );
    let Some(turn) = summary.turn.filter(|_| active) else { return Task::none() };
    if detail.live.connection.as_ref().is_some_and(|(active, _)| *active == turn) {
        return Task::none();
    }
    let Some(scope) = &app.subagents.scope else { return Task::none() };
    let (parent, child, directory) =
        (scope.parent.clone(), detail.id.clone(), scope.directory.clone());
    let resume = detail.live.resume(turn);
    let endpoint = crate::app::gateway_client();
    let id = detail.scroll.clone();
    let task = Task::run(
        iced::stream::channel(128, async move |mut send| {
            let mut delivered_terminal = false;
            if let Ok(client) = endpoint {
                let client = gateway_session::GatewaySessionClient::new(client.transport().clone());
                let _ = client
                    .stream_subagent_chat(
                        &parent,
                        &child,
                        directory.as_deref(),
                        turn,
                        resume.as_ref().map(|(stream, cursor)| (stream.as_str(), *cursor)),
                        |cursor, event| {
                            let terminal = matches!(
                                event,
                                GatewayChatStreamEvent::Done { .. }
                                    | GatewayChatStreamEvent::Error(_)
                            );
                            let delivered = send.try_send(Action::Frame(cursor, event)).is_ok();
                            delivered_terminal = terminal && delivered;
                            delivered && !terminal
                        },
                    )
                    .await;
            }
            let _ = send.send(Action::Closed { terminal: delivered_terminal }).await;
        }),
        move |action| stream_message(id.clone(), turn, action),
    );
    let (task, handle) = task.abortable();
    detail.live.connection = Some((turn, handle.abort_on_drop()));
    task
}

fn stream_message(id: Id, turn: u64, action: Action) -> Message {
    message(Event::Live(id, turn, action))
}

pub(super) fn update(app: &mut App, id: Id, turn: u64, action: Action) -> Task<Message> {
    let Some(detail) = app.subagents.selected.as_mut().filter(|detail| detail.scroll == id) else {
        return Task::none();
    };
    if matches!(action, Action::Reconnect) {
        return subscribe(app);
    }
    if !matches!(action, Action::Flush)
        && !detail.live.connection.as_ref().is_some_and(|(active, _)| *active == turn)
    {
        return Task::none();
    }
    let now = crate::app::time::now_ms();
    match action {
        Action::Closed { terminal } => {
            detail.live.connection = None;
            if terminal {
                return super::refresh(app, false);
            }
            return crate::app::message::after(
                std::time::Duration::from_millis(500),
                stream_message(id, turn, Action::Reconnect),
            );
        }
        Action::Frame(cursor, event) => match apply_frame(detail, turn, cursor, event, now) {
            Effect::Unchanged => Task::none(),
            Effect::Changed => super::snap_detail(app),
            Effect::ScheduleFlush => {
                schedule_flush(detail, stream_message(id, turn, Action::Flush))
            }
            Effect::Started | Effect::Finished => {
                detail.history.pending = None;
                Task::batch([super::refresh_history(app, true), super::snap_detail(app)])
            }
        },
        Action::Flush if flush(detail, turn, now) => super::snap_detail(app),
        Action::Flush => Task::none(),
        Action::Reconnect => unreachable!("reconnect handled before reducing events"),
    }
}

pub(super) fn apply_frame(
    detail: &mut Detail,
    turn: u64,
    cursor: u64,
    event: GatewayChatStreamEvent,
    now: u64,
) -> Effect {
    let event = match event {
        GatewayChatStreamEvent::Other(payload) if payload["type"] == "chat.started" => {
            let Ok(started) = serde_json::from_value::<Started>(payload) else {
                return Effect::Unchanged;
            };
            if detail.live.turn.as_ref().is_some_and(|live| {
                live.number == turn && live.assistant_id() == Some(started.message_id.as_str())
            }) {
                return Effect::Unchanged;
            }
            detail.live.pending_delta.clear();
            detail.live.flush_scheduled = false;
            detail.live.turn = Some(Turn::new(turn, cursor, started));
            detail.rebuild_projection();
            return Effect::Started;
        }
        event => event,
    };

    let Some(live) = detail
        .live
        .turn
        .as_mut()
        .filter(|live| live.number == turn && live.cursor < cursor && !live.finished)
    else {
        return Effect::Unchanged;
    };
    live.cursor = cursor;
    if let GatewayChatStreamEvent::Delta(delta) = event {
        return match stream_events::queue_delta(
            &live.tail,
            &mut detail.live.pending_delta,
            &mut detail.live.flush_scheduled,
            true,
            delta,
        ) {
            DeltaEffect::Immediate(delta) => {
                stream_events::apply_delta(
                    &mut live.messages,
                    &mut live.ids,
                    &mut live.tail,
                    delta,
                    now,
                );
                detail.sync_live_tail();
                Effect::Changed
            }
            DeltaEffect::Schedule => Effect::ScheduleFlush,
            DeltaEffect::Buffered => Effect::Unchanged,
        };
    }
    flush_delta(&mut detail.live, turn, now);
    let live = detail.live.turn.as_mut().expect("live turn just checked");
    live.apply_other(event, now);
    let finished = live.finished;
    detail.sync_live_tail();
    if finished { Effect::Finished } else { Effect::Changed }
}

pub(super) fn schedule_flush(detail: &Detail, message: Message) -> Task<Message> {
    crate::app::message::after(
        stream_events::stream_delta_flush_interval(Some(detail.id.as_str()), &detail.id),
        message,
    )
}

pub(super) fn flush(detail: &mut Detail, turn: u64, now: u64) -> bool {
    if !flush_delta(&mut detail.live, turn, now) {
        return false;
    }
    detail.sync_live_tail();
    true
}

pub(super) fn finish_incomplete(detail: &mut Detail, turn: u64, now: u64) {
    flush_delta(&mut detail.live, turn, now);
    if let Some(live) =
        detail.live.turn.as_mut().filter(|live| live.number == turn && !live.finished)
    {
        live.finish(now);
        detail.sync_live_tail();
    }
}

fn flush_delta(state: &mut State, turn: u64, now: u64) -> bool {
    let Some(live) = state.turn.as_mut().filter(|live| live.number == turn) else { return false };
    state.flush_scheduled = false;
    let delta = std::mem::take(&mut state.pending_delta);
    if delta.is_empty() {
        return false;
    }
    stream_events::apply_delta(&mut live.messages, &mut live.ids, &mut live.tail, delta, now);
    true
}
