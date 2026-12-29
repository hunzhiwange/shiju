#[cfg(all(not(test), not(target_arch = "wasm32")))]
use super::{
    ActiveRunner,
    Arc,
    Editor,
    EditorAction,
    RunnerControl,
    V3Action,
    V3GatewayApp,
    mpsc,
    push_runner_error,
};
#[cfg(any(test, target_arch = "wasm32"))]
use super::{
    ActiveRunner,
    ActiveStream,
    ActiveStreamKind,
    Arc,
    AtomicBool,
    Editor,
    EditorAction,
    GatewayChatStreamEvent,
    RunnerControl,
    StreamMessage,
    V3Action,
    V3GatewayApp,
    WorkflowRunOwnership,
    mpsc,
    push_runner_error,
};

impl ActiveRunner {
    pub(crate) fn new() -> Self {
        Self::new_with_editor(Arc::new(|draft| {
            Editor::new().edit(draft).map_err(|error| error.to_string())
        }))
    }

    pub(crate) fn new_with_editor(editor: Arc<EditorAction>) -> Self {
        let (host_sender, host_receiver) = mpsc::channel();
        Self {
            active_stream: None,
            collaboration: None,
            chat_submission: None,
            title_request_id: None,
            workflow_run: None,
            transcript_pager: None,
            collaboration_detail: None,
            native_copy_requested: false,
            session_bootstrap_in_flight: false,
            directory_switch_generation: 0,
            directory_switch_source: None,
            editor_in_flight: false,
            interaction_in_flight: false,
            catalog_requested: false,
            file_search_generation: 0,
            file_search_query: None,
            session_diff_generation: 0,
            session_picker_generation: 0,
            session_picker_in_flight: None,
            doctor_generation: 0,
            cron_generation: 0,
            task_detail_generation: 0,
            workspace_files_generation: 0,
            hooks_generation: 0,
            hook_catalog_directory: None,
            hook_catalog: None,
            hook_mutation: None,
            editor,
            host_sender,
            host_receiver,
        }
    }

    pub(super) fn stoppable_collaboration(&self, app: &V3GatewayApp) -> Option<usize> {
        let stream = self.active_stream.as_ref()?;
        let turn = self.collaboration.as_ref()?;
        let run = &turn.view.snapshot()?.run;
        if !turn.owns(app)
            || turn.stopping
            || stream.request_id != run.request_id
            || !turn.view.actions().contains(&vw_api_session::CollaborationAction::Stop)
        {
            return None;
        }
        app.bridge.collaboration_runs.iter().position(|(_, s)| s.run.run_id == run.run_id)
    }

    pub(crate) fn execute_action(
        &mut self,
        app: &mut V3GatewayApp,
        action: V3Action,
    ) -> RunnerControl {
        if let V3Action::Select { surface, item_id } = &action
            && surface == "collaboration"
        {
            if let Some(id) = item_id.strip_prefix("stop/") {
                if let Ok(index) = id.parse::<usize>()
                    && !app.widget().has_overlay()
                    && app.state.overlays.active().is_none()
                    && self.stoppable_collaboration(app) == Some(index)
                {
                    return self.execute_command(
                        app,
                        super::TuiControllerCommand::CancelActiveSubmission,
                        None,
                    );
                }
            } else {
                self.open_collaboration_detail(app, item_id);
            }
            return RunnerControl::Continue;
        }
        let recovery = match &action {
            V3Action::BoundPrompt { message, .. } => Some(*message.clone()),
            V3Action::Submit { text, attachments } | V3Action::Queue { text, attachments } => {
                Some(vw_tui::UserMessage::new(text.clone(), attachments.clone()))
            }
            _ => None,
        };
        if self.session_bootstrap_in_flight && recovery.is_some() {
            if let Some(message) = recovery {
                app.widget_mut().recover_message(message);
            }
            push_runner_error(app, "session history is still loading; retry in a moment");
            return RunnerControl::Continue;
        }
        if self.active_stream.is_some()
            && matches!(
                action,
                V3Action::Submit { .. } | V3Action::BoundPrompt { queue: false, .. }
            )
        {
            if let Some(message) = recovery {
                app.widget_mut().recover_message(message);
            }
            push_runner_error(
                app,
                "a gateway stream is already active; queue the follow-up instead",
            );
            return RunnerControl::Continue;
        }
        if self.directory_switch_source.is_some() && recovery.is_some() {
            if let Some(message) = recovery {
                app.widget_mut().recover_message(message);
            }
            push_runner_error(app, "a directory switch is already in progress");
            return RunnerControl::Continue;
        }
        let command = match app.handle_action(action) {
            Ok(command) => command,
            Err(error) => {
                if let Some(message) = recovery {
                    app.widget_mut().recover_message(message);
                }
                push_runner_error(app, error);
                app.show_next_interaction();
                return RunnerControl::Continue;
            }
        };
        self.execute_command(app, command, recovery)
    }

    #[cfg(test)]
    pub(crate) fn install_test_stream(
        &mut self,
        events: impl IntoIterator<Item = GatewayChatStreamEvent>,
    ) {
        let (sender, receiver) = mpsc::channel();
        for event in events {
            sender.send(StreamMessage::ChatEvent(event)).expect("test stream receiver");
        }
        self.active_stream = Some(ActiveStream {
            kind: ActiveStreamKind::Chat,
            request_id: "test-stream".to_string(),
            receiver,
            cancel: Arc::new(AtomicBool::new(false)),
        });
    }

    pub(super) fn start_next_queued_prompt(&mut self, app: &mut V3GatewayApp) {
        if self.active_stream.is_some()
            || self.native_copy_requested
            || self.directory_switch_source.is_some()
            || self.session_bootstrap_in_flight
            || self
                .collaboration
                .as_ref()
                .is_some_and(|turn| turn.outcome_unknown && turn.owns(app))
        {
            return;
        }
        let Some(message) = app.widget_mut().pop_queued_message() else {
            return;
        };
        let _ = self.execute_action(app, message.into_action(false));
    }

    pub(super) fn refresh_pager(&mut self, app: &V3GatewayApp, width: u16) {
        if self.collaboration_detail.is_some() {
            self.refresh_detail(app, width);
            return;
        }
        if let Some(pager) = self.transcript_pager.as_mut()
            && pager.needs_source_refresh(app.widget().transcript_revision()) {
                pager.replace_committed(app.transcript_lines(u16::MAX, true));
            }
    }

    pub(super) fn handle_pager_key(&mut self, key: crossterm::event::KeyEvent) {
        let Some(pager) = self.transcript_pager.as_mut() else {
            return;
        };
        pager.handle_key_event(key);
        if pager.is_done() {
            self.transcript_pager = None;
            self.collaboration_detail = None;
        }
    }

    #[cfg(test)]
    pub(crate) fn has_active_stream(&self) -> bool {
        self.active_stream.is_some()
    }

    #[cfg(test)]
    pub(crate) fn active_request_id(&self) -> Option<&str> {
        self.active_stream.as_ref().map(|stream| stream.request_id.as_str())
    }

    #[cfg(test)]
    pub(crate) fn active_stream_kind(&self) -> Option<&'static str> {
        self.active_stream.as_ref().map(|stream| match stream.kind {
            ActiveStreamKind::Collaboration => "collaboration",
            ActiveStreamKind::Chat => "chat",
            ActiveStreamKind::PlanRun => "plan-run",
            ActiveStreamKind::Workflow => "workflow",
        })
    }

    #[cfg(test)]
    pub(crate) fn last_workflow_run(&self) -> Option<&WorkflowRunOwnership> {
        self.workflow_run.as_ref()
    }

    #[cfg(test)]
    pub(crate) fn last_workflow_request_id(&self) -> Option<&str> {
        self.workflow_run.as_ref().map(WorkflowRunOwnership::request_id)
    }

    pub(crate) fn has_transcript_pager(&self) -> bool {
        self.transcript_pager.is_some()
    }

    pub(crate) fn editor_in_flight(&self) -> bool {
        self.editor_in_flight
    }

    #[cfg(test)]
    pub(crate) fn interaction_in_flight(&self) -> bool {
        self.interaction_in_flight
    }

    #[cfg(test)]
    pub(crate) fn directory_switch_in_flight(&self) -> bool {
        self.directory_switch_source.is_some()
    }

    #[cfg(test)]
    pub(crate) fn hook_catalog_contains(
        &self,
        plugin_id: &str,
        hook_hash: &str,
        trusted: bool,
    ) -> bool {
        self.hook_catalog
            .as_ref()
            .and_then(|catalog| catalog.find(plugin_id, hook_hash))
            .is_some_and(|hook| hook.trusted == trusted)
    }

    #[cfg(test)]
    pub(crate) fn hook_mutation_in_flight(&self) -> bool {
        self.hook_mutation.is_some()
    }

}
