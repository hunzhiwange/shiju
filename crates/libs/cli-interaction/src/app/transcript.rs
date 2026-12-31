#[cfg(any(test, target_arch = "wasm32"))]
use super::{
    Backend, CustomTerminal, GatewayV3Bridge, Line, TerminalMode, TranscriptPager, V3GatewayApp,
    Write, insert_history_lines, io,
};
#[cfg(all(not(test), not(target_arch = "wasm32")))]
use super::{GatewayV3Bridge, Line, TerminalMode, TranscriptPager, V3GatewayApp};

impl V3GatewayApp {
    pub(crate) fn terminal_mode(&self) -> TerminalMode {
        self.terminal_mode
    }

    pub(super) fn command_status_text(&self) -> String {
        let display = GatewayV3Bridge::session_display_data(&self.runtime, &self.state);
        format!(
            "Gateway: {}\nSession: {}\nModel: {}\nPermissions: {}",
            display.gateway_endpoint,
            display.session_id.as_deref().unwrap_or("not created"),
            display.model,
            display.permissions,
        )
    }

    pub(crate) fn transcript_pager(&self, _width: u16) -> TranscriptPager {
        TranscriptPager::new(self.transcript_lines(u16::MAX, true))
    }

    pub(crate) fn transcript_lines(&self, width: u16, include_active: bool) -> Vec<Line<'static>> {
        self.widget.transcript_lines(width, include_active)
    }

    #[cfg(test)]
    pub(crate) fn insert_committed_history<B>(
        &self,
        terminal: &mut CustomTerminal<B>,
        width: u16,
    ) -> io::Result<()>
    where
        B: Backend<Error = io::Error> + Write,
    {
        insert_history_lines(terminal, self.transcript_lines(width, false))
    }

    pub(crate) fn resize_reflow_lines(&mut self, width: u16) -> Option<Vec<Line<'static>>> {
        let change = self.transcript_reflow.note_width(width);
        if change.changed {
            self.transcript_reflow.mark_reflowed_width(width);
            Some(self.transcript_lines(width, true))
        } else {
            None
        }
    }
}

pub(super) struct CollaborationDetail {
    parent: String,
    directory: std::path::PathBuf,
    rows: Vec<String>,
    report: Option<std::sync::mpsc::Receiver<Option<Vec<String>>>>,
    width: u16,
}

impl super::ActiveRunner {
    pub(super) fn open_collaboration_detail(&mut self, app: &V3GatewayApp, item: &str) {
        let Some((run, step)) = item.split_once('/') else { return };
        let (Ok(run), Ok(step)) = (run.parse::<usize>(), step.parse::<usize>()) else { return };
        let Some((_, snapshot)) = app.bridge.collaboration_runs.get(run) else { return };
        let Some(node) = snapshot.attempts.get(step) else { return };
        if app.widget.has_overlay() || app.state.overlays.active().is_some() {
            return;
        }
        let mut rows =
            vec!["Esc back · ↑↓ scroll".to_owned(), crate::bridge::attempt_row(step, node)];
        if let Some(turn) = node.turn {
            rows.push(format!("Turn {turn}"));
        }
        if node.actions.contains(&vw_api_session::CollaborationAction::ViewEvidence) {
            rows.extend(
                node.evidence_refs
                    .iter()
                    .map(|s| format!("Evidence · {}", crate::bridge::public_line(s))),
            );
        }
        let report = if node.child_session_id.is_some() && node.turn.is_some() {
            let runtime = app.runtime.clone();
            let run = snapshot.run.clone();
            let attempt = node.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(child_report(runtime, run, attempt));
            });
            Some(rx)
        } else {
            None
        };
        self.collaboration_detail = Some(CollaborationDetail {
            parent: snapshot.run.parent_session_id.clone(),
            directory: app.runtime.directory().to_owned(),
            rows,
            report,
            width: 0,
        });
        self.transcript_pager = Some(TranscriptPager::new(Vec::new()));
        self.refresh_pager(app, crossterm::terminal::size().map_or(80, |size| size.0));
        if let Some(pager) = &mut self.transcript_pager {
            pager.scroll_to_top();
        }
    }

    pub(super) fn refresh_detail(&mut self, app: &V3GatewayApp, width: u16) -> bool {
        let Some(detail) = &mut self.collaboration_detail else {
            return false;
        };
        if app.state.session.session_id.as_deref() != Some(detail.parent.as_str())
            || app.runtime.directory() != detail.directory
            || app.widget.has_overlay()
            || app.state.overlays.active().is_some()
        {
            self.transcript_pager = None;
            self.collaboration_detail = None;
            return true;
        }
        let mut changed = false;
        if let Some(rx) = &detail.report {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                result => {
                    detail.report = None;
                    detail.width = 0;
                    changed = true;
                    if let Ok(Some(report)) = result {
                        detail.rows.push("Child report".into());
                        detail.rows.extend(report);
                    } else {
                        detail.rows.push("Child report unavailable".into());
                    }
                }
            }
        }
        if detail.width != width {
            detail.width = width;
            changed = true;
            let mut rows = detail.rows.clone();
            if detail.report.is_some() {
                rows.push("Loading child report…".into());
            }
            let event = vw_tui::V3DisplayEvent::Collaboration { rows };
            if let Some(pager) = &mut self.transcript_pager {
                pager.replace_committed(vw_tui::render_display_event(
                    &event,
                    width.saturating_sub(3).max(1),
                ));
            }
        }
        changed
    }
}

fn child_report(
    runtime: super::GatewayUiRuntime,
    run: vw_api_session::CollaborationRun,
    attempt: vw_api_session::CollaborationAttempt,
) -> Option<Vec<String>> {
    // Recheck the relationship at navigation time. Never use a pasted or stale child ID.
    let snapshot = cli_gateway_transport::gateway::block_on_gateway(async {
        runtime
            .collaboration_snapshot(&run.parent_session_id, &run.run_id)
            .await
            .map_err(|e| e.to_string())
    })
    .ok()?;
    if snapshot.run.request_id != run.request_id
        || snapshot.run.parent_message_id != run.parent_message_id
        || snapshot.run.seq < run.seq
    {
        return None;
    }
    let mut view = session_ui_types::CollaborationView::default();
    view.apply_snapshot(snapshot);
    let node = view.node(&attempt.step_id, attempt.attempt)?;
    let session_ui_types::CollaborationDetail::ChildSession(child) =
        view.detail(&attempt.step_id, attempt.attempt)?
    else {
        return None;
    };
    if !node.actions.contains(&vw_api_session::CollaborationAction::ViewEvidence)
        || Some(child) != attempt.child_session_id.as_deref()
        || node.turn != attempt.turn
        || node.version != attempt.version
    {
        return None;
    }
    let session = runtime.session_ui_load_blocking(child).ok()?;
    report_lines(&session, &node.evidence_refs)
}

pub(crate) fn report_lines(
    session: &session_ui_types::ChatSession,
    evidence: &[String],
) -> Option<Vec<String>> {
    // Only the referenced assistant delivery is a report. Ignore prompts, tools and reasoning.
    let state = super::TuiState::from_chat_session(session);
    state.messages.iter().rev().find_map(|message| {
        let super::UiMessage::Assistant(answer) = message else { return None };
        let id = answer.base.id.as_str().strip_prefix("gateway:")?;
        if !evidence.iter().any(|reference| reference == id) {
            return None;
        }
        let text = answer.text.split("<think").next()?.trim();
        (!text.is_empty()).then(|| text.lines().map(crate::bridge::public_line).collect())
    })
}
