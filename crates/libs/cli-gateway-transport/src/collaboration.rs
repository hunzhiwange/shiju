//! The callback owns presentation. Returning false only detaches the observer.
//! Only stop_collaboration sends a stop request.
use crate::gateway::{GatewayUiRuntime, block_on_gateway};
use crate::stream_adapter::{CollaborationFrame, adapt_collaboration_frame};
use cli_interaction_model::{UiRuntimeEvent, UiRuntimeTerminalEvent};
use serde::Serialize;
use session_ui_types::{
    CollaborationUpdate, CollaborationView, collaboration_error_code, collaboration_stream_reason,
};
use std::time::Duration;
use vw_api_session::{
    CollaborationCatalog, CollaborationIntent, CollaborationSnapshot, CollaborationStatus as Status,
};
use vw_gateway_client::{
    CollaborationClientError as ClientError, CollaborationRunPage, GatewayChatStreamRequest,
    is_gateway_unavailable_error,
};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum CollaborationWait {
    Start,
    #[default]
    Terminal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CollaborationExit {
    Accepted,
    Succeeded,
    Failed,
    Blocked,
    Interrupted,
    Cancelled,
    Rejected,
    Unavailable,
    Unknown,
    TimedOut,
    Detached,
}

impl CollaborationExit {
    pub fn success(self) -> bool {
        matches!(self, Self::Accepted | Self::Succeeded)
    }
}

pub enum CollaborationEvent<'a> {
    Progress(&'a CollaborationSnapshot),
    Chat(UiRuntimeEvent),
}

impl CollaborationEvent<'_> {
    /// Keep ordinary chat (including tool output and questions) off the machine stream.
    pub fn json_line(&self) -> Option<String> {
        let Self::Progress(snapshot) = self else { return None };
        Some(
            serde_json::json!({"type":"progress","request_id":snapshot.run.request_id,
            "parent_session_id":snapshot.run.parent_session_id,"run_id":snapshot.run.run_id,
            "snapshot":snapshot})
            .to_string(),
        )
    }
}

#[derive(Debug, Serialize)]
pub struct CollaborationResult {
    pub exit: CollaborationExit,
    pub request_id: Option<String>,
    pub parent_session_id: Option<String>,
    pub run_id: Option<String>,
    pub snapshot: Option<CollaborationSnapshot>,
    pub answer: Option<String>,
    pub reason: Option<String>,
    #[serde(skip)]
    pub chat_terminal: Option<UiRuntimeTerminalEvent>,
}

impl CollaborationResult {
    /// Emit exactly once after the progress callback finishes.
    pub fn json_line(&self) -> String {
        #[derive(Serialize)]
        struct Line<'a> {
            #[serde(rename = "type")]
            kind: &'static str,
            #[serde(flatten)]
            result: &'a CollaborationResult,
        }
        serde_json::to_string(&Line { kind: "result", result: self })
            .expect("public collaboration DTO")
    }
}

#[derive(Default)]
struct Observer {
    parent: Option<String>,
    run_id: Option<String>,
    request: Option<String>,
    view: CollaborationView,
    text: String,
    terminal: Option<UiRuntimeTerminalEvent>,
}

impl Observer {
    fn finish(self, exit: CollaborationExit, reason: Option<String>) -> CollaborationResult {
        let snapshot = self.view.snapshot().cloned().map(public_snapshot);
        let answer = (exit == CollaborationExit::Succeeded).then(|| {
            if !self.text.is_empty()
                && matches!(&self.terminal, Some(UiRuntimeTerminalEvent::Done { .. }))
            {
                self.text
            } else {
                snapshot.as_ref().unwrap().run.summary.clone()
            }
        });
        CollaborationResult {
            exit,
            request_id: self.request,
            parent_session_id: self.parent,
            run_id: self.run_id,
            snapshot,
            answer,
            reason,
            chat_terminal: match self.terminal {
                Some(done @ UiRuntimeTerminalEvent::Done { .. }) => Some(done),
                Some(UiRuntimeTerminalEvent::Cancelled {
                    usage,
                    message_id,
                    parent_message_id,
                    ..
                }) => Some(UiRuntimeTerminalEvent::Cancelled {
                    reason: Some("cancelled".into()),
                    usage,
                    message_id,
                    parent_message_id,
                }),
                _ => None,
            },
        }
    }

    fn terminal_exit(&self) -> Option<CollaborationExit> {
        Some(match self.view.terminal()? {
            Status::Succeeded => CollaborationExit::Succeeded,
            Status::Failed => CollaborationExit::Failed,
            Status::Cancelled => CollaborationExit::Cancelled,
            Status::Blocked => CollaborationExit::Blocked,
            Status::Interrupted => CollaborationExit::Interrupted,
            _ => return None,
        })
    }

    fn outcome(self, exit: CollaborationExit) -> CollaborationResult {
        if self.view.terminal().is_none() {
            return self.finish(exit, None);
        }
        let run = &self.view.snapshot().unwrap().run;
        let reason = (!exit.success()).then(|| {
            run.error.map(collaboration_error_code).unwrap_or_else(|| {
                serde_json::to_value(run.status).unwrap().as_str().unwrap().to_owned()
            })
        });
        self.finish(exit, reason)
    }

    fn notify(&self, on_event: &mut impl FnMut(CollaborationEvent<'_>) -> bool) -> bool {
        self.view.terminal().is_some()
            || self.view.snapshot().is_none_or(|s| on_event(CollaborationEvent::Progress(s)))
    }

    async fn poll(
        &mut self,
        rt: &GatewayUiRuntime,
        wait: CollaborationWait,
        on_event: &mut impl FnMut(CollaborationEvent<'_>) -> bool,
    ) -> Result<CollaborationExit, ClientError> {
        let parent = self.parent.as_deref().unwrap();
        let run = self.run_id.as_deref().unwrap();
        loop {
            let snapshot = rt.collaboration_snapshot(parent, run).await?;
            if self.request.as_ref().is_some_and(|id| id != &snapshot.run.request_id)
                || self
                    .view
                    .snapshot()
                    .is_some_and(|s| s.run.parent_message_id != snapshot.run.parent_message_id)
            {
                return Err(ClientError::InvalidResponse);
            }
            self.request.get_or_insert_with(|| snapshot.run.request_id.clone());
            let newer = snapshot.run.seq > self.view.seq();
            let update = self.view.apply_snapshot(snapshot);
            if newer && update == CollaborationUpdate::Ignored {
                return Err(ClientError::InvalidResponse);
            }
            if let Some(exit) = self.terminal_exit() {
                return Ok(exit);
            }
            if update != CollaborationUpdate::Ignored && !self.notify(on_event) {
                return Ok(CollaborationExit::Detached);
            }
            if wait == CollaborationWait::Start && self.view.snapshot().is_some() {
                return Ok(CollaborationExit::Accepted);
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
}

pub fn client_reason(error: &ClientError) -> String {
    match error {
        ClientError::Business(code) => collaboration_error_code(*code),
        ClientError::Transport(_) => "gateway_unavailable".into(),
        ClientError::InvalidResponse => "invalid_event".into(),
        ClientError::Http(401 | 403) => "denied".into(),
        ClientError::Http(400) => "invalid_input".into(),
        ClientError::Http(409) => "conflict".into(),
        ClientError::Http(_) => "snapshot_unavailable".into(),
    }
}

impl GatewayUiRuntime {
    fn collaboration_directory(&self) -> Result<String, ClientError> {
        self.directory_value()
            .ok_or(ClientError::Business(vw_api_session::CollaborationError::MissingProject))
    }

    pub fn collaboration_request(
        &self,
        base: &GatewayChatStreamRequest,
        intent: &CollaborationIntent,
    ) -> Result<GatewayChatStreamRequest, String> {
        self.collaboration_directory().map_err(|e| client_reason(&e))?;
        let mut body = self.prepare_stream_request(base);
        body.set_collaboration(intent).map_err(|_| "invalid_input".to_owned())?;
        Ok(body)
    }

    pub async fn collaboration_agents(&self) -> Result<CollaborationCatalog, ClientError> {
        self.client().collaboration_agents(Some(&self.collaboration_directory()?)).await
    }

    pub async fn collaboration_runs(
        &self,
        parent: Option<&str>,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<CollaborationRunPage, ClientError> {
        let directory = self.collaboration_directory()?;
        match parent {
            Some(id) => {
                self.client().session_collaborations(id, Some(&directory), cursor, limit).await
            }
            None => self.client().collaboration_runs(Some(&directory), cursor, limit).await,
        }
    }

    pub async fn collaboration_snapshot(
        &self,
        parent: &str,
        run: &str,
    ) -> Result<CollaborationSnapshot, ClientError> {
        let snapshot = self
            .client()
            .collaboration_snapshot(parent, run, Some(&self.collaboration_directory()?))
            .await?;
        checked_snapshot(snapshot, parent, run)
    }

    pub async fn stop_collaboration(
        &self,
        parent: &str,
        run: &str,
        expected_seq: u64,
    ) -> Result<CollaborationSnapshot, ClientError> {
        let snapshot = self
            .client()
            .stop_collaboration(parent, run, Some(&self.collaboration_directory()?), expected_seq)
            .await?;
        checked_snapshot(snapshot, parent, run)
    }

    pub async fn wait_collaboration(
        &self,
        parent: &str,
        run: &str,
        timeout: Duration,
        mut on_event: impl FnMut(CollaborationEvent<'_>) -> bool,
    ) -> CollaborationResult {
        let mut observer = Observer {
            parent: Some(parent.into()),
            run_id: Some(run.into()),
            ..Default::default()
        };
        match tokio::time::timeout(
            timeout,
            observer.poll(self, CollaborationWait::Terminal, &mut on_event),
        )
        .await
        {
            Err(_) => observer.finish(CollaborationExit::TimedOut, Some("wait_timeout".into())),
            Ok(Err(err)) => observer.finish(CollaborationExit::Unknown, Some(client_reason(&err))),
            Ok(Ok(exit)) => observer.outcome(exit),
        }
    }

    pub fn stream_collaboration_blocking(
        &self,
        body: &GatewayChatStreamRequest,
        request_id: &str,
        wait: CollaborationWait,
        on_event: impl FnMut(CollaborationEvent<'_>) -> bool,
    ) -> Result<CollaborationResult, String> {
        block_on_gateway(async {
            Ok(self.stream_collaboration(body, request_id, wait, on_event).await)
        })
    }

    pub async fn stream_collaboration(
        &self,
        body: &GatewayChatStreamRequest,
        request_id: &str,
        wait: CollaborationWait,
        mut on_event: impl FnMut(CollaborationEvent<'_>) -> bool,
    ) -> CollaborationResult {
        use CollaborationExit::*;
        let mut state = Observer {
            parent: body
                .session_id
                .as_ref()
                .map(|id| id.as_ref().to_owned())
                .or_else(|| self.session_id().map(str::to_owned)),
            request: Some(request_id.into()),
            ..Default::default()
        };
        if let Err(err) = self.collaboration_directory() {
            return state.finish(Rejected, Some(client_reason(&err)));
        }
        if request_id.trim().is_empty() || !matches!(body.collaboration(), Ok(Some(_))) {
            return state.finish(Rejected, Some("invalid_input".into()));
        }
        let mut early = None;
        let result = self
            .stream_chat_resumable(
                body,
                request_id,
                || false,
                |event| {
                    // Tool progress also becomes a UI delta. Only wire text belongs to the answer.
                    if let vw_gateway_client::GatewayChatStreamEvent::Delta(text) = &event {
                        state.text.push_str(text);
                    }
                    match adapt_collaboration_frame(event) {
                        Err(_) => {
                            early = Some((Unknown, Some("invalid_event".into())));
                            false
                        }
                        Ok(CollaborationFrame::Change(delta)) => {
                            let run = &delta.run;
                            if run.request_id != request_id
                                || state
                                    .parent
                                    .as_ref()
                                    .is_some_and(|p| p != &run.parent_session_id)
                                || state.run_id.as_ref().is_some_and(|id| id != &run.run_id)
                            {
                                early = Some((Unknown, Some("identity_mismatch".into())));
                                return false;
                            }
                            state.parent.get_or_insert_with(|| run.parent_session_id.clone());
                            state.run_id.get_or_insert_with(|| run.run_id.clone());
                            match state.view.apply_delta(delta) {
                                CollaborationUpdate::RequestSnapshot => return false,
                                CollaborationUpdate::Applied => {}
                                _ => return true,
                            }
                            if wait == CollaborationWait::Start {
                                early = Some((Accepted, None));
                                return false;
                            }
                            if !state.notify(&mut on_event) {
                                early = Some((Detached, None));
                                return false;
                            }
                            true
                        }
                        Ok(CollaborationFrame::Chat(UiRuntimeEvent::Terminal(terminal))) => {
                            state.terminal = Some(terminal);
                            true
                        }
                        Ok(CollaborationFrame::Chat(chat)) => {
                            let keep = on_event(CollaborationEvent::Chat(chat));
                            if !keep {
                                early = Some((Detached, None));
                            }
                            keep
                        }
                    }
                },
            )
            .await;
        if let Some(exit) = state.terminal_exit() {
            return state.outcome(exit);
        }
        if let Some((exit, reason)) = early {
            return state.finish(exit, reason);
        }
        if state.run_id.is_some() {
            return match state.poll(self, wait, &mut on_event).await {
                Ok(exit) => state.outcome(exit),
                Err(err) => state.finish(Unknown, Some(client_reason(&err))),
            };
        }
        if let Some(UiRuntimeTerminalEvent::Error(error)) = &state.terminal {
            let reason = collaboration_stream_reason(error);
            return state.finish(Rejected, Some(reason));
        }
        if let Err(error) = result {
            if error.starts_with("gateway stream failed: 4") {
                let reason = collaboration_stream_reason(&error);
                return state.finish(Rejected, Some(reason));
            }
            if is_gateway_unavailable_error(&error) {
                return state.finish(Unavailable, Some("gateway_unavailable".into()));
            }
        }
        state.finish(Unknown, Some("missing_snapshot".into()))
    }
}

fn public_snapshot(mut snapshot: CollaborationSnapshot) -> CollaborationSnapshot {
    if !session_ui_types::collaboration_can_stop(&snapshot.run) {
        snapshot.run.actions.retain(|a| *a != vw_api_session::CollaborationAction::Stop);
    }
    snapshot
}

fn checked_snapshot(
    snapshot: CollaborationSnapshot,
    parent: &str,
    run: &str,
) -> Result<CollaborationSnapshot, ClientError> {
    if snapshot.run.parent_session_id != parent
        || snapshot.run.run_id != run
        || snapshot.run.seq == 0
        || snapshot.run.request_id.trim().is_empty()
        || snapshot.run.parent_message_id.trim().is_empty()
    {
        return Err(ClientError::InvalidResponse);
    }
    Ok(public_snapshot(snapshot))
}
