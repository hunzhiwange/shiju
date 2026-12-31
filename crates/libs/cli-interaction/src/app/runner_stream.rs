use super::runner_host::DrainOutcome;
use super::{
    ActiveRunner, ActiveStreamKind, GatewayStreamAttemptResult, Ordering, STREAM_EVENT_BUDGET,
    StreamMessage, TryRecvError, UiRuntimeEvent, UiRuntimeTerminalEvent, UiTurnTerminal,
    V3GatewayApp, push_runner_error, spawn_session_title_read, terminal_from_error_message,
};

impl ActiveRunner {
    pub(super) fn drain_active_stream_with_activity(
        &mut self,
        app: &mut V3GatewayApp,
    ) -> DrainOutcome {
        let Some(stream) = self.active_stream.as_mut() else {
            let rev_before = app.widget().transcript_revision();
            self.start_next_queued_prompt(app);
            return DrainOutcome {
                changed: self.active_stream.is_some()
                    || app.widget().transcript_revision() != rev_before,
                work_remaining: false,
            };
        };
        if stream.kind == ActiveStreamKind::Collaboration
            && !self.collaboration.as_ref().is_some_and(|turn| turn.owns(app))
        {
            self.active_stream = None;
            self.chat_submission = None;
            self.collaboration = None;
            return DrainOutcome { changed: true, work_remaining: false };
        }
        let mut terminal = None;
        let mut processed = 0;

        for _ in 0..STREAM_EVENT_BUDGET {
            match stream.receiver.try_recv() {
                Ok(StreamMessage::CollaborationCatalog(submission, catalog)) => {
                    let turn = self.collaboration.as_mut().expect("collaboration stream");
                    let prepared = catalog.and_then(|catalog| {
                        turn.start(app, *submission, catalog, self.chat_submission.as_ref())
                    });
                    match prepared {
                        Ok((runtime, request)) => super::workers::start_collaboration(
                            stream,
                            runtime,
                            request,
                            app.pending_first_response,
                        ),
                        Err(error) => {
                            if let Some(message) = self.chat_submission.take() {
                                app.widget_mut().recover_message(message);
                            }
                            self.active_stream = None;
                            self.collaboration = None;
                            push_runner_error(app, error);
                        }
                    }
                    return DrainOutcome { changed: true, work_remaining: false };
                }
                Ok(StreamMessage::CollaborationProgress(snapshot)) => {
                    processed += 1;
                    let turn = self.collaboration.as_mut().expect("collaboration stream");
                    if snapshot.run.request_id == stream.request_id
                        && (app.pending_first_response
                            || turn.parent.as_deref()
                                == Some(snapshot.run.parent_session_id.as_str()))
                    {
                        turn.bind_parent(app, &snapshot.run.parent_session_id);
                        turn.view.apply_snapshot(*snapshot);
                        app.project_collaboration(&turn.view);
                        turn.send_stop(app, self.host_sender.clone());
                    }
                }
                Ok(StreamMessage::CollaborationFinished(result)) => {
                    processed += 1;
                    let turn = self.collaboration.as_mut().expect("collaboration stream");
                    turn.finish(app, *result);
                }
                Ok(StreamMessage::ChatEvent(event)) => {
                    processed += 1;
                    if !stream.cancel.load(Ordering::Acquire) {
                        app.accept_gateway_event(event);
                    }
                }
                Ok(StreamMessage::ChatPublished { preview, recovered }) => {
                    processed += 1;
                    if stream.cancel.load(Ordering::Acquire)
                        || app.runtime().session_id() != Some(preview.id.as_str())
                    {
                        continue;
                    }
                    if let Some(snapshot) = recovered {
                        app.restore_recovered_chat(&snapshot);
                    }
                    if app.apply_chat_publication(preview) {
                        self.title_request_id = Some(stream.request_id.clone());
                        spawn_session_title_read(
                            app.runtime().clone(),
                            stream.request_id.clone(),
                            self.host_sender.clone(),
                        );
                    }
                }
                Ok(StreamMessage::WorkflowEvent(event)) => {
                    processed += 1;
                    let Some(ownership) = self.workflow_run.as_mut() else {
                        push_runner_error(app, "workflow stream event has no owned run state");
                        continue;
                    };
                    if ownership.request_id() != stream.request_id {
                        push_runner_error(app, "workflow stream request ownership does not match");
                        continue;
                    }
                    let events = ownership.project_event(event);
                    let pause_question = ownership.pause_question();
                    for event in events {
                        app.accept_runtime_event(event);
                    }
                    match pause_question {
                        Ok(question) => app.replace_workflow_pause_question(question),
                        Err(error) => push_runner_error(app, error),
                    }
                }
                Ok(StreamMessage::RuntimeEvent(event)) => {
                    processed += 1;
                    if stream.kind == ActiveStreamKind::Collaboration
                        && matches!(&event, UiRuntimeEvent::Message(super::UiMessage::Thinking(_)))
                    {
                        continue;
                    }
                    if stream.kind == ActiveStreamKind::Collaboration
                        && let UiRuntimeEvent::Delta(text) = &event
                        && !text.is_empty()
                    {
                        self.collaboration.as_mut().unwrap().received_text.push_str(text);
                    }
                    app.accept_runtime_event(event);
                }
                Ok(StreamMessage::Finished(result)) => {
                    processed += 1;
                    terminal = Some(result);
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    terminal = Some(Err("gateway stream worker disconnected".to_string()));
                    break;
                }
            }
        }

        let Some(result) = terminal else {
            return DrainOutcome {
                changed: processed > 0,
                work_remaining: processed == STREAM_EVENT_BUDGET,
            };
        };
        let kind = stream.kind;
        let needs_plan_terminal = kind == ActiveStreamKind::PlanRun
            && app.state().runtime.active_plan_run_request_id.is_some();
        let needs_workflow_terminal = kind == ActiveStreamKind::Workflow
            && self.workflow_run.as_ref().is_some_and(|ownership| {
                ownership.request_id() == stream.request_id && ownership.terminal_events() == 0
            });
        let stream_error = match result {
            Ok(
                GatewayStreamAttemptResult::Terminated | GatewayStreamAttemptResult::CallerStopped,
            ) => None,
            Ok(GatewayStreamAttemptResult::Incomplete) => {
                Some("gateway stream ended before a terminal event".to_string())
            }
            Err(error) => Some(format!("gateway stream failed: {error}")),
        };
        if let Some(error) = stream_error {
            if kind == ActiveStreamKind::Collaboration {
                let turn = self.collaboration.as_mut().unwrap();
                if !turn.started {
                    if let Some(message) = self.chat_submission.take() {
                        app.widget_mut().recover_message(message);
                    }
                    push_runner_error(app, error);
                } else if turn.view.terminal().is_none() {
                    turn.outcome_unknown = true;
                    turn.view.sync_failed();
                    app.project_collaboration(&turn.view);
                    app.accept_runtime_event(UiRuntimeEvent::Terminal(
                        UiRuntimeTerminalEvent::Error(
                            "Disconnected · collaboration outcome unknown".into(),
                        ),
                    ));
                }
            } else if kind == ActiveStreamKind::Chat {
                app.accept_runtime_event(UiRuntimeEvent::Terminal(terminal_from_error_message(
                    error,
                )));
            } else {
                push_runner_error(app, error);
            }
        }
        if needs_plan_terminal {
            app.accept_runtime_event(UiRuntimeEvent::Terminal(UiRuntimeTerminalEvent::Error(
                "plan-run stream ended before a terminal event".to_string(),
            )));
        }
        if needs_workflow_terminal
            && let Some(ownership) = self.workflow_run.as_mut()
            && let Some(terminal) = ownership.project_local_terminal(UiRuntimeTerminalEvent::Error(
                "workflow stream ended before a terminal event".to_string(),
            ))
        {
            app.accept_runtime_event(terminal);
        }
        if matches!(kind, ActiveStreamKind::Chat | ActiveStreamKind::Collaboration) {
            if matches!(app.state.status.turn_terminal, UiTurnTerminal::Done { .. }) {
                app.state.session_options.acp_session_mode =
                    cli_interaction_model::session_mode::AcpSessionMode::Reuse;
                if app.state.session.fork_execution_started == Some(false) {
                    app.state.session.fork_execution_started = Some(true);
                }
                if app.state.session_options.uses_native()
                    && app.state.session.session_id.is_some()
                    && app.state.session_options.native_catalog.is_some()
                    && let Err(error) = app.refresh_native()
                {
                    push_runner_error(app, error);
                }
            }
            if let Some(message) = self.chat_submission.take()
                && (app.pending_first_response
                    || (kind == ActiveStreamKind::Collaboration
                        && self
                            .collaboration
                            .as_ref()
                            .is_some_and(|t| t.view.snapshot().is_none())))
                && !matches!(app.state.status.turn_terminal, UiTurnTerminal::Done { .. })
                && app.widget().draft().is_empty()
                && app.widget().attachments().is_empty()
            {
                app.widget_mut().restore_message(message);
            }
        } else if let Err(error) = app.persist_session_snapshot() {
            push_runner_error(app, format!("session save failed: {error}"));
        }
        self.active_stream = None;
        self.start_next_queued_prompt(app);
        DrainOutcome { changed: true, work_remaining: false }
    }
}

impl super::CollaborationTurn {
    pub(super) fn owns(&self, app: &V3GatewayApp) -> bool {
        self.directory == app.runtime().directory() && self.parent == app.state.session.session_id
    }

    fn start(
        &mut self,
        app: &mut V3GatewayApp,
        mut submission: super::PromptSubmission,
        catalog: vw_api_session::CollaborationCatalog,
        message: Option<&vw_tui::UserMessage>,
    ) -> Result<(super::GatewayUiRuntime, super::GatewayChatStreamRequest), String> {
        if self.stop_pending {
            return Err("Collaboration cancelled before dispatch.".into());
        }
        if *submission.execution != app.state.session_options.execution_snapshot() {
            return Err("Session settings changed. Submit the collaboration again.".into());
        }
        let mut runtime = app.runtime().clone();
        // Only existing parents can be named. The gateway allocates new ones.
        if app.pending_first_response {
            submission.session_id = None;
            runtime.bind_session_seed(None, app.state.session.scope.clone(), None);
        }
        let request = crate::request::collaboration_request(
            app.state(),
            &runtime,
            &submission,
            catalog,
            app.pending_first_response,
        )?;
        super::reduce_tui_state(
            &mut app.state,
            super::TuiAction::PromptValueSet(submission.text.clone()),
        );
        super::reduce_tui_state(
            &mut app.state,
            super::TuiAction::PromptSubmissionStarted(submission.clone()),
        );
        app.record_submission_attachments(&submission);
        app.widget_mut().push_history(super::V3DisplayEvent::User {
            text: submission.text,
            attachments: message.map(|m| m.attachments.clone()).unwrap_or_default(),
        });
        app.widget_mut().set_status(vw_tui::V3ChatStatus::running("Collaboration", None));
        self.started = true;
        Ok((runtime, request))
    }

    fn bind_parent(&mut self, app: &mut V3GatewayApp, parent: &str) {
        if !app.pending_first_response {
            return;
        }
        self.parent = Some(parent.to_owned());
        app.bind_draft(parent.to_owned());
        app.pending_first_response = false;
        if let Some(active) = app.state.prompt.active_submission.as_mut() {
            active.session_id = self.parent.clone();
        }
        for message in app.state.messages.iter_mut().rev() {
            match message {
                super::UiMessage::Attachment(attachment) => {
                    attachment.base.session_id = self.parent.clone()
                }
                super::UiMessage::User(user) => {
                    user.base.session_id = self.parent.clone();
                    break;
                }
                _ => {}
            }
        }
    }

    pub(super) fn send_stop(
        &mut self,
        app: &mut V3GatewayApp,
        sender: super::mpsc::Sender<super::HostMessage>,
    ) {
        if !self.stop_pending || self.stopping {
            return;
        }
        let Some(snapshot) = self.view.snapshot() else { return };
        self.stop_pending = false;
        if !self.view.actions().contains(&vw_api_session::CollaborationAction::Stop) {
            push_runner_error(app, "Stop is unavailable for this collaboration.");
            return;
        }
        self.stopping = true;
        super::workers::stop_collaboration(app.runtime().clone(), snapshot.run.clone(), sender);
    }

    fn finish(
        &mut self,
        app: &mut V3GatewayApp,
        result: cli_gateway_transport::collaboration::CollaborationResult,
    ) {
        use cli_gateway_transport::collaboration::CollaborationExit;
        if let Some(snapshot) = result.snapshot {
            self.bind_parent(app, &snapshot.run.parent_session_id);
            self.view.apply_snapshot(snapshot);
        }
        self.outcome_unknown =
            matches!(result.exit, CollaborationExit::Unknown | CollaborationExit::TimedOut);
        if self.outcome_unknown {
            self.view.sync_failed();
        }
        app.project_collaboration(&self.view);
        let terminal = match result.exit {
            CollaborationExit::Succeeded => {
                // A recovered snapshot can complete a partially streamed answer.
                if let Some(answer) = result.answer
                    && !answer.is_empty()
                    && !self.received_text.ends_with(&answer)
                {
                    let remaining = answer.strip_prefix(&self.received_text).unwrap_or(&answer);
                    app.accept_runtime_event(UiRuntimeEvent::Delta(remaining.to_owned()));
                }
                self.received_text.clear();
                match result.chat_terminal {
                    Some(done @ UiRuntimeTerminalEvent::Done { .. }) => done,
                    _ => UiRuntimeTerminalEvent::Done {
                        finish_reason: None,
                        usage: None,
                        message_id: None,
                        parent_message_id: None,
                    },
                }
            }
            CollaborationExit::Unknown => UiRuntimeTerminalEvent::Error(
                "Collaboration outcome unknown · reload the session for updates".into(),
            ),
            CollaborationExit::TimedOut => {
                UiRuntimeTerminalEvent::Error("Collaboration timed out · outcome unknown".into())
            }
            CollaborationExit::Cancelled => match result.chat_terminal {
                Some(cancelled @ UiRuntimeTerminalEvent::Cancelled { .. }) => cancelled,
                _ => UiRuntimeTerminalEvent::Cancelled {
                    reason: result.reason.as_deref().map(crate::bridge::public_line),
                    usage: None,
                    message_id: None,
                    parent_message_id: None,
                },
            },
            exit => UiRuntimeTerminalEvent::Error(format!(
                "Collaboration {exit:?}: {}",
                crate::bridge::public_line(result.reason.as_deref().unwrap_or_default())
            )),
        };
        app.accept_runtime_event(UiRuntimeEvent::Terminal(terminal));
    }
}

#[cfg(test)]
impl ActiveRunner {
    pub(crate) fn collaboration_view(&self) -> Option<&session_ui_types::CollaborationView> {
        self.collaboration.as_ref().map(|turn| &turn.view)
    }
}
