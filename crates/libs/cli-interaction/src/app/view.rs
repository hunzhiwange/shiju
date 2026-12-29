#[cfg(all(not(test), not(target_arch = "wasm32")))]
use super::{
    ChatWidget, ChatWidgetConfig, GatewayUiRuntime, GatewayV3Bridge, PermissionMode,
    ReasoningEffort, SESSION_HISTORY_DISPLAY_LIMIT, TuiState, UiMessage, UiStepState, V3Attachment,
    V3AttachmentKind, V3DisplayEvent, V3SelectionItem, V3StepStatus,
    command_palette_items_with_integrations,
};
#[cfg(any(test, target_arch = "wasm32"))]
use super::{
    ChatWidget, ChatWidgetConfig, GatewayUiRuntime, GatewayV3Bridge, PermissionMode,
    ReasoningEffort, SESSION_HISTORY_DISPLAY_LIMIT, TuiState, UiMessage, UiStepState, V3Attachment,
    V3AttachmentKind, V3DisplayEvent, V3SelectionItem, V3StepStatus,
    command_palette_items_with_integrations,
};

pub(super) fn build_session_widget(
    runtime: &GatewayUiRuntime,
    state: &TuiState,
    draft: Option<&str>,
) -> ChatWidget {
    let display_data = GatewayV3Bridge::session_display_data(runtime, state);
    let mut widget = ChatWidget::new(ChatWidgetConfig::default());
    widget.set_command_palette_items(command_palette_items_with_integrations(
        &state.integration_catalog,
    ));
    widget.push_session_header(display_data);
    replay_session_history(&mut widget, state);
    if let Some(draft) = draft {
        widget.replace_draft(draft);
    }
    widget
}

pub(super) fn setting_item(id: &str, label: &str, selected: bool) -> V3SelectionItem {
    V3SelectionItem {
        id: id.to_string(),
        label: label.to_string(),
        description: selected.then(|| "当前值".to_string()),
        search_value: Some(format!("{id} {label}")),
        is_current: selected,
        ..V3SelectionItem::default()
    }
}

pub(super) fn read_only_item(id: &str, label: &str, description: &str) -> V3SelectionItem {
    V3SelectionItem {
        id: id.to_string(),
        label: label.to_string(),
        description: Some(description.to_string()),
        search_value: Some(format!("{id} {label} {description}")),
        disabled: true,
        disabled_reason: Some("状态由 Gateway 管理".to_string()),
        ..V3SelectionItem::default()
    }
}

pub(super) fn selectable_item(id: &str, label: &str, description: &str) -> V3SelectionItem {
    V3SelectionItem {
        id: id.to_string(),
        label: label.to_string(),
        description: Some(description.to_string()),
        search_value: Some(format!("{id} {label} {description}")),
        ..V3SelectionItem::default()
    }
}

pub(super) fn effort_id(effort: ReasoningEffort) -> &'static str {
    match effort {
        ReasoningEffort::Auto => "auto",
        ReasoningEffort::None => "none",
        ReasoningEffort::Max => "max",
        ReasoningEffort::Minimal => "minimal",
        ReasoningEffort::Low => "low",
        ReasoningEffort::Medium => "medium",
        ReasoningEffort::High => "high",
        ReasoningEffort::XHigh => "xhigh",
    }
}

pub(super) fn permission_mode_id(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::Default => "default",
        PermissionMode::Plan => "plan",
        PermissionMode::AcceptEdits => "accept-edits",
        PermissionMode::Bypass => "bypass",
    }
}

fn replay_messages(messages: &[UiMessage]) -> impl Iterator<Item = &UiMessage> {
    let visible = messages.iter().filter(|message| match message {
        UiMessage::Step(_) => false,
        UiMessage::Thinking(block) => !block.collapsed,
        _ => true,
    });
    let skip = visible.clone().count().saturating_sub(SESSION_HISTORY_DISPLAY_LIMIT);
    visible.skip(skip)
}

pub(super) fn replay_session_history(widget: &mut ChatWidget, state: &TuiState) {
    for message in replay_messages(&state.messages) {
        widget.push_history(display_event_from_message(message));
    }
}

pub(super) fn display_event_from_message(message: &UiMessage) -> V3DisplayEvent {
    match message {
        UiMessage::User(message) => {
            V3DisplayEvent::User { text: message.text.clone(), attachments: Vec::new() }
        }
        UiMessage::Assistant(message) => {
            V3DisplayEvent::Assistant { markdown: message.text.clone() }
        }
        UiMessage::ToolCall(message) => V3DisplayEvent::ToolCall {
            call_id: message
                .call_id
                .clone()
                .unwrap_or_else(|| message.base.id.as_str().to_string()),
            tool: message.tool_name.clone(),
            command: message
                .arguments
                .clone()
                .or_else(|| message.summary.clone())
                .unwrap_or_default(),
        },
        UiMessage::ToolResult(message) => V3DisplayEvent::ToolResult {
            call_id: message
                .call_id
                .clone()
                .unwrap_or_else(|| message.base.id.as_str().to_string()),
            tool: message.tool_name.clone(),
            command: message.command.clone().unwrap_or_default(),
            output: message.content.clone(),
            exit_code: i32::from(message.is_error),
            duration_ms: 0,
        },
        UiMessage::Thinking(message) => V3DisplayEvent::Thinking { text: message.content.clone() },
        UiMessage::Step(message) => V3DisplayEvent::Step {
            title: message
                .finish_reason
                .clone()
                .unwrap_or_else(|| format!("step {}", message.step_index)),
            status: match message.state {
                UiStepState::Pending => V3StepStatus::Pending,
                UiStepState::Running => V3StepStatus::InProgress,
                UiStepState::Complete => V3StepStatus::Completed,
                UiStepState::Cancelled | UiStepState::Failed => V3StepStatus::Failed,
            },
        },
        UiMessage::System(message) => V3DisplayEvent::System { text: message.text.clone() },
        UiMessage::Error(message) => V3DisplayEvent::Error { message: message.message.clone() },
        UiMessage::Attachment(message) => V3DisplayEvent::Attachment {
            attachment: V3Attachment {
                kind: match message.kind {
                    cli_interaction_model::UiAttachmentKind::Image => V3AttachmentKind::Image,
                    cli_interaction_model::UiAttachmentKind::PastedText => {
                        V3AttachmentKind::PastedText
                    }
                    cli_interaction_model::UiAttachmentKind::Resource
                    | cli_interaction_model::UiAttachmentKind::Link => V3AttachmentKind::Resource,
                    cli_interaction_model::UiAttachmentKind::File => V3AttachmentKind::File,
                },
                label: message.name.clone(),
                path: (!message.uri.trim().is_empty()).then(|| message.uri.clone()),
                media_type: message.media_type.clone(),
                text: message.preview.clone().or_else(|| message.alt_text.clone()),
                bytes: None,
            },
        },
        UiMessage::Progress(message) => V3DisplayEvent::Progress {
            label: message.label.clone(),
            detail: match (message.current, message.total) {
                (Some(current), Some(total)) => Some(format!("{current}/{total}")),
                (Some(current), None) => Some(current.to_string()),
                _ => None,
            },
        },
        UiMessage::CompactBoundary(message) => {
            V3DisplayEvent::CompactBoundary { summary: message.summary.clone() }
        }
        UiMessage::Unknown(message) => V3DisplayEvent::Unknown {
            type_name: message.external_kind.clone(),
            detail: message.summary.clone(),
        },
    }
}

impl super::V3GatewayApp {
    pub(crate) fn project_collaboration(&mut self, view: &session_ui_types::CollaborationView) {
        let Some(snapshot) = view.snapshot() else { return };
        if self.state.session.session_id.as_deref() != Some(snapshot.run.parent_session_id.as_str())
        {
            return;
        }
        let disconnected =
            view.sync() == session_ui_types::CollaborationSync::Failed && view.terminal().is_none();
        let runs = &mut self.bridge.collaboration_runs;
        if let Some((_, old)) = runs.iter_mut().find(|(_, s)| s.run.run_id == snapshot.run.run_id) {
            if old.run.seq > snapshot.run.seq || (old.run.seq == snapshot.run.seq && !disconnected)
            {
                return;
            }
            old.clone_from(snapshot);
        } else {
            let anchor = self
                .state
                .messages
                .iter()
                .rev()
                .find_map(|m| match m {
                    UiMessage::User(user) => Some(user.base.id.as_str().to_owned()),
                    _ => None,
                })
                .unwrap_or_default();
            runs.push((anchor, snapshot.clone()));
        }
        let can_stop = view.actions().contains(&vw_api_session::CollaborationAction::Stop);
        self.widget.set_collaboration(
            crate::bridge::collaboration_event(snapshot, disconnected, can_stop),
            view.terminal().is_some(),
        );
    }

    pub(super) fn select_collaboration(&mut self, stop: Option<usize>) {
        if self.widget.has_overlay() || self.state.overlays.active().is_some() {
            return;
        }
        let mut items = Vec::new();
        for (index, (_, snapshot)) in self.bridge.collaboration_runs.iter().enumerate().rev() {
            for (i, node) in snapshot.attempts.iter().enumerate() {
                items.push(selectable_item(
                    &format!("{index}/{i}"),
                    &crate::bridge::attempt_row(i, node),
                    &format!("Run {} · {:?}", index + 1, snapshot.run.status),
                ));
            }
        }
        if let Some(index) = stop {
            items.push(selectable_item(
                &format!("stop/{index}"),
                "Stop collaboration",
                "Active run only",
            ));
        }
        if !items.is_empty() {
            self.widget.show_selection_overlay(
                "collaboration",
                "↑↓ select · Enter confirm · Esc back",
                items,
            );
        }
    }
}

impl super::V3GatewayApp {
    // The receiver belongs to the session bridge. Switching sessions drops it,
    // including late responses from an earlier visit to the same parent.
    pub(crate) fn poll_collaboration_history(&mut self) {
        if self.bridge.history_message_count.is_none() {
            self.bridge.history_message_count = Some(self.state.messages.len());
            let Some(parent) = self.state.session.session_id.clone() else { return };
            let anchors = replay_messages(&self.state.messages)
                .filter_map(|m| m.base().id.as_str().strip_prefix("gateway:").map(str::to_owned))
                .collect::<std::collections::HashSet<_>>();
            if anchors.is_empty() {
                return;
            }
            let runtime = self.runtime.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            self.bridge.history_rx = Some(rx);
            std::thread::spawn(move || {
                let result = cli_gateway_transport::gateway::block_on_gateway(async {
                    let mut cursor = None;
                    let mut snapshots = Vec::new();
                    loop {
                        let page = runtime
                            .collaboration_runs(Some(&parent), cursor.as_deref(), 50)
                            .await
                            .map_err(|e| e.to_string())?;
                        for run in page.runs {
                            if run.parent_session_id == parent
                                && anchors.contains(&run.parent_message_id)
                            {
                                let snapshot = runtime
                                    .collaboration_snapshot(&parent, &run.run_id)
                                    .await
                                    .map_err(|e| e.to_string())?;
                                if snapshot.run.parent_message_id == run.parent_message_id {
                                    snapshots.push(snapshot);
                                }
                            }
                        }
                        if page.next_cursor.is_none() || page.next_cursor == cursor {
                            break;
                        }
                        cursor = page.next_cursor;
                    }
                    Ok(snapshots)
                });
                let _ = tx.send(result);
            });
        }
        let Some(rx) = &self.bridge.history_rx else { return };
        match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Ok(Ok(snapshots)) => self.restore_collaborations(snapshots),
            _ => self.widget.push_history(V3DisplayEvent::System {
                text: "Collaboration history unavailable".into(),
            }),
        }
        self.bridge.history_rx = None;
    }

    pub(crate) fn restore_collaborations(
        &mut self,
        mut snapshots: Vec<vw_api_session::CollaborationSnapshot>,
    ) {
        let Some(parent) = self.state.session.session_id.clone() else { return };
        let mut history = session_ui_types::CollaborationHistory::new(parent);
        snapshots.sort_by_key(|s| s.run.created_at_ms);
        for snapshot in snapshots {
            history.apply_snapshot(snapshot);
        }
        let mut inserted = 0;
        let count = self.bridge.history_message_count.unwrap_or(self.state.messages.len());
        let Some(original) = self.state.messages.get(..count) else { return };
        for (index, message) in replay_messages(original).enumerate() {
            let id = message.base().id.as_str();
            let Some(raw) = id.strip_prefix("gateway:") else { continue };
            for view in history.for_message(raw) {
                let Some(snapshot) = view.snapshot() else { continue };
                if self
                    .bridge
                    .collaboration_runs
                    .iter()
                    .any(|(_, s)| s.run.run_id == snapshot.run.run_id)
                {
                    continue;
                }
                // Header occupies cell zero. Preserve turns appended while the fetch was pending.
                let position =
                    index + 1 + inserted + usize::from(matches!(message, UiMessage::User(_)));
                if position > self.widget.history_len() {
                    continue;
                }
                self.widget.insert_history(
                    position,
                    crate::bridge::collaboration_event(snapshot, false, false),
                );
                self.bridge.collaboration_runs.push((id.into(), snapshot.clone()));
                inserted += 1;
            }
        }
    }
}
