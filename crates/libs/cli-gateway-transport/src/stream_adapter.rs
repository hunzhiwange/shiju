use cli_interaction_model::{UiRuntimeEvent, UiRuntimeTerminalEvent};
use serde_json::Value;
use vw_api_task::TaskPlanRunStreamEventDto;
use vw_gateway_client::{
    GatewayChatStreamEvent, GatewayChatUsage, GatewayTypedChatStreamEvent,
    GatewayWorkflowStreamEvent, normalize_chat_stream_event, normalize_chat_tool_event,
};

use cli_interaction_model::{
    UiAttachment, UiAttachmentKind, UiCompactBoundary, UiMessage, UiMessageBase, UiMessageId,
    UiMessageOrigin, UiProgressMessage, UiUnknownMessage,
};

pub fn terminal_from_error_message(error: String) -> UiRuntimeTerminalEvent {
    let message = normalize_optional_string(Some(error))
        .unwrap_or_else(|| "gateway stream failed".to_string());

    if let Ok(parsed) = serde_json::from_str::<message_types::AssistantError>(&message) {
        return terminal_from_assistant_error(parsed);
    }

    terminal_from_plain_error(message)
}

fn terminal_from_assistant_error(error: message_types::AssistantError) -> UiRuntimeTerminalEvent {
    use message_types::AssistantError;

    match error {
        AssistantError::MessageAbortedError { message } => UiRuntimeTerminalEvent::Cancelled {
            reason: normalize_optional_string(Some(message)),
            usage: None,
            message_id: None,
            parent_message_id: None,
        },
        AssistantError::MessageOutputLengthError => {
            UiRuntimeTerminalEvent::Error("Model output length exceeded".to_string())
        }
        AssistantError::Unknown { message } => {
            let message = normalize_optional_string(Some(message))
                .unwrap_or_else(|| "gateway stream failed".to_string());
            terminal_from_plain_error(message)
        }
        AssistantError::ProviderAuthError { provider_id, message } => {
            let message = normalize_optional_string(Some(message)).unwrap_or_else(|| {
                normalize_optional_string(Some(provider_id))
                    .map(|provider_id| format!("{provider_id} authentication failed"))
                    .unwrap_or_else(|| "provider authentication failed".to_string())
            });
            UiRuntimeTerminalEvent::Error(message)
        }
        AssistantError::ContextOverflowError { message, .. }
        | AssistantError::APIError { message, .. } => UiRuntimeTerminalEvent::Error(
            normalize_optional_string(Some(message))
                .unwrap_or_else(|| "gateway stream failed".to_string()),
        ),
    }
}

fn terminal_from_plain_error(message: String) -> UiRuntimeTerminalEvent {
    match classify_terminal_marker(Some(&message)) {
        TerminalMarker::Done => UiRuntimeTerminalEvent::Error(message),
        TerminalMarker::Cancelled => UiRuntimeTerminalEvent::Cancelled {
            reason: Some(message),
            usage: None,
            message_id: None,
            parent_message_id: None,
        },
        TerminalMarker::TimedOut => UiRuntimeTerminalEvent::TimedOut {
            message,
            usage: None,
            message_id: None,
            parent_message_id: None,
        },
    }
}

pub fn adapt_task_plan_run_event(event: TaskPlanRunStreamEventDto) -> Vec<UiRuntimeEvent> {
    match event {
        TaskPlanRunStreamEventDto::PlanningStarted { task_id, plan_dir, session_id } => vec![
            UiRuntimeEvent::PlanRunTaskStarted { task_id: task_id.clone() },
            plan_run_progress(
                &task_id,
                "planning",
                format!("正在规划：{plan_dir}"),
                None,
                None,
                false,
                Some(session_id),
            ),
        ],
        TaskPlanRunStreamEventDto::SessionDelta { delta, .. } => {
            vec![UiRuntimeEvent::Delta(delta)]
        }
        TaskPlanRunStreamEventDto::SessionWaiting {
            task_id,
            session_id,
            active_descendant_session_ids,
        } => vec![plan_run_progress(
            &task_id,
            "waiting",
            format!("等待 {} 个子智能体完成", active_descendant_session_ids.len()),
            None,
            None,
            false,
            Some(session_id),
        )],
        TaskPlanRunStreamEventDto::PlanCreated { task_id, subtask_count, session_id, .. } => {
            vec![plan_run_progress(
                &task_id,
                "plan-created",
                format!("计划已创建，共 {subtask_count} 个子任务"),
                Some(subtask_count as u64),
                Some(subtask_count as u64),
                true,
                Some(session_id),
            )]
        }
        TaskPlanRunStreamEventDto::BatchStarted { task_id, batch, subtask_ids } => {
            vec![plan_run_progress(
                &task_id,
                &format!("batch-{batch}-started"),
                format!("批次 {batch} 开始，共 {} 个子任务", subtask_ids.len()),
                Some(0),
                Some(subtask_ids.len() as u64),
                false,
                None,
            )]
        }
        TaskPlanRunStreamEventDto::BatchFinished { task_id, batch, subtask_ids, success } => {
            vec![plan_run_progress(
                &task_id,
                &format!("batch-{batch}-finished"),
                format!("批次 {batch} {}", if success { "已完成" } else { "执行失败" }),
                Some(subtask_ids.len() as u64),
                Some(subtask_ids.len() as u64),
                true,
                None,
            )]
        }
        TaskPlanRunStreamEventDto::GoalTurnStarted { task_id, turn, session_id, reason } => {
            vec![plan_run_progress(
                &task_id,
                &format!("goal-turn-{turn}"),
                format!("目标续轮 {turn}：{reason}"),
                Some(u64::from(turn)),
                None,
                false,
                Some(session_id),
            )]
        }
        TaskPlanRunStreamEventDto::GoalEvaluated {
            task_id,
            turn,
            achieved,
            reason,
            session_id,
        } => vec![plan_run_progress(
            &task_id,
            &format!("goal-evaluated-{turn}"),
            format!("目标评估 {turn}：{}（{reason}）", if achieved { "已达成" } else { "未达成" }),
            Some(u64::from(turn)),
            None,
            achieved,
            Some(session_id),
        )],
        TaskPlanRunStreamEventDto::SubtaskStarted {
            task_id,
            batch,
            subtask_id,
            title,
            session_id,
            ..
        } => vec![plan_run_progress(
            &task_id,
            &format!("subtask-{subtask_id}-started"),
            format!("批次 {batch} · {title}"),
            None,
            None,
            false,
            Some(session_id),
        )],
        TaskPlanRunStreamEventDto::SubtaskFinished {
            task_id,
            subtask_id,
            title,
            success,
            output,
            error,
            session_id,
            ..
        } => {
            let validation_failed = !success && output.is_some();
            let mut events = vec![plan_run_progress(
                &task_id,
                &format!("subtask-{subtask_id}-finished"),
                format!(
                    "{}：{title}",
                    if success {
                        "子任务完成"
                    } else if validation_failed {
                        "子任务验收未通过，待修正"
                    } else {
                        "子任务失败"
                    }
                ),
                None,
                None,
                true,
                Some(session_id),
            )];
            for text in [output, error].into_iter().flatten().filter(|text| !text.trim().is_empty())
            {
                events.push(UiRuntimeEvent::Delta(format!("{text}\n")));
            }
            events
        }
        TaskPlanRunStreamEventDto::Blocked { task_id, reason, session_id, .. } => vec![
            plan_run_progress(
                &task_id,
                "blocked",
                format!("计划运行已阻塞：{reason}"),
                None,
                None,
                true,
                Some(session_id),
            ),
            UiRuntimeEvent::Terminal(UiRuntimeTerminalEvent::Error(format!(
                "计划运行已阻塞：{reason}"
            ))),
        ],
        TaskPlanRunStreamEventDto::Finished { task_id, status, output, session_id, .. } => {
            let mut events = vec![plan_run_progress(
                &task_id,
                "finished",
                format!("计划运行已结束：{status}"),
                None,
                None,
                true,
                session_id,
            )];
            if !output.trim().is_empty() {
                events.push(UiRuntimeEvent::Delta(output));
            }
            events.push(UiRuntimeEvent::Terminal(UiRuntimeTerminalEvent::Done {
                finish_reason: Some(status),
                usage: None,
                message_id: None,
                parent_message_id: None,
            }));
            events
        }
        TaskPlanRunStreamEventDto::Error { message, .. } => {
            vec![UiRuntimeEvent::Terminal(UiRuntimeTerminalEvent::Error(message))]
        }
        TaskPlanRunStreamEventDto::Cancelled { .. } => {
            vec![UiRuntimeEvent::Terminal(UiRuntimeTerminalEvent::Cancelled {
                reason: Some("计划运行已取消".to_string()),
                usage: None,
                message_id: None,
                parent_message_id: None,
            })]
        }
    }
}

pub fn adapt_gateway_workflow_stream_event(
    event: GatewayWorkflowStreamEvent,
) -> Vec<UiRuntimeEvent> {
    match event {
        GatewayWorkflowStreamEvent::WorkflowStarted { task_id, workflow_run_id, .. } => {
            vec![workflow_progress(
                &task_id,
                &workflow_run_id,
                "started",
                "Workflow 已启动".to_string(),
                false,
            )]
        }
        GatewayWorkflowStreamEvent::NodeStarted { task_id, workflow_run_id, data } => {
            let label = workflow_node_label(&data);
            vec![workflow_progress(
                &task_id,
                &workflow_run_id,
                &format!("node-{}-started", workflow_node_key(&data)),
                format!("节点开始：{label}"),
                false,
            )]
        }
        GatewayWorkflowStreamEvent::NodeFinished { task_id, workflow_run_id, data } => {
            let label = workflow_node_label(&data);
            vec![workflow_progress(
                &task_id,
                &workflow_run_id,
                &format!("node-{}-finished", workflow_node_key(&data)),
                format!("节点完成：{label}"),
                true,
            )]
        }
        GatewayWorkflowStreamEvent::TextChunk { text, .. } => {
            (!text.is_empty()).then_some(UiRuntimeEvent::Delta(text)).into_iter().collect()
        }
        GatewayWorkflowStreamEvent::Message { answer, .. } => (!answer.trim().is_empty())
            .then_some(UiRuntimeEvent::Delta(answer))
            .into_iter()
            .collect(),
        GatewayWorkflowStreamEvent::WorkflowFinished { task_id, workflow_run_id, data, pause } => {
            let status = data
                .get("status")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|status| !status.is_empty())
                .unwrap_or("completed");
            let mut events = vec![workflow_progress(
                &task_id,
                &workflow_run_id,
                "finished",
                match pause.as_ref() {
                    Some(pause) => format!("Workflow 已暂停：{}", pause.title),
                    None => format!("Workflow 已结束：{status}"),
                },
                true,
            )];
            let terminal = if matches!(status, "failed" | "error") {
                UiRuntimeTerminalEvent::Error(format!("workflow finished with status {status}"))
            } else {
                UiRuntimeTerminalEvent::Done {
                    finish_reason: Some(if pause.is_some() {
                        "paused".to_string()
                    } else {
                        status.to_string()
                    }),
                    usage: None,
                    message_id: None,
                    parent_message_id: None,
                }
            };
            events.push(UiRuntimeEvent::Terminal(terminal));
            events
        }
        GatewayWorkflowStreamEvent::MessageEnd { message_id, .. } => {
            vec![UiRuntimeEvent::Terminal(UiRuntimeTerminalEvent::Done {
                finish_reason: Some("message_end".to_string()),
                usage: None,
                message_id: (!message_id.trim().is_empty()).then_some(message_id),
                parent_message_id: None,
            })]
        }
        GatewayWorkflowStreamEvent::Error(error) => {
            let code = error.code.trim();
            let message = error.message.trim();
            let visible = match (code.is_empty(), message.is_empty()) {
                (false, false) => format!("{code}: {message}"),
                (false, true) => code.to_string(),
                (true, false) => message.to_string(),
                (true, true) => "workflow stream failed".to_string(),
            };
            vec![UiRuntimeEvent::Terminal(UiRuntimeTerminalEvent::Error(visible))]
        }
        GatewayWorkflowStreamEvent::Unknown { event_type, .. } => {
            vec![UiRuntimeEvent::Unknown {
                event_type: Some(format!(
                    "workflow.{}",
                    event_type.as_deref().unwrap_or("unknown")
                )),
            }]
        }
    }
}

fn workflow_progress(
    task_id: &str,
    workflow_run_id: &str,
    phase: &str,
    label: String,
    completed: bool,
) -> UiRuntimeEvent {
    let stable_id = if workflow_run_id.trim().is_empty() { task_id } else { workflow_run_id };
    UiRuntimeEvent::Message(UiMessage::Progress(UiProgressMessage {
        base: UiMessageBase::new(UiMessageId::local(format!("workflow-run-{stable_id}-{phase}")))
            .with_origin(UiMessageOrigin::Gateway { event_type: format!("workflow.{phase}") }),
        label,
        current: None,
        total: None,
        completed,
    }))
}

fn workflow_node_label(data: &Value) -> String {
    ["title", "node_name", "name", "node_id", "id"]
        .into_iter()
        .find_map(|field| data.get(field).and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("未命名节点")
        .to_string()
}

fn workflow_node_key(data: &Value) -> String {
    workflow_node_label(data)
        .chars()
        .map(|character| if character.is_ascii_alphanumeric() { character } else { '-' })
        .collect()
}

fn plan_run_progress(
    task_id: &str,
    phase: &str,
    label: String,
    current: Option<u64>,
    total: Option<u64>,
    completed: bool,
    session_id: Option<String>,
) -> UiRuntimeEvent {
    let mut base = UiMessageBase::new(UiMessageId::local(format!("plan-run-{task_id}-{phase}")))
        .with_origin(UiMessageOrigin::Gateway { event_type: format!("task_plan_run.{phase}") });
    if let Some(session_id) = session_id {
        base = base.with_session_id(session_id);
    }
    UiRuntimeEvent::Message(UiMessage::Progress(UiProgressMessage {
        base,
        label,
        current,
        total,
        completed,
    }))
}

pub fn adapt_gateway_stream_event(event: GatewayChatStreamEvent) -> UiRuntimeEvent {
    if let GatewayChatStreamEvent::Other(value) = &event
        && value.get("type").and_then(Value::as_str) == Some("chat.content")
    {
        return adapt_gateway_content_event(value);
    }
    if let GatewayChatStreamEvent::Other(value) = &event
        && let Some(tool_event) = normalize_chat_tool_event(value)
    {
        return UiRuntimeEvent::Delta(tool_event.legacy_delta());
    }

    match normalize_chat_stream_event(event) {
        GatewayTypedChatStreamEvent::Delta(delta) => UiRuntimeEvent::Delta(delta),
        GatewayTypedChatStreamEvent::ContextLoaded { paths } => {
            UiRuntimeEvent::ContextLoaded { paths }
        }
        GatewayTypedChatStreamEvent::StepStart(event) => UiRuntimeEvent::StepStart {
            step_index: event.step_index,
            created_ms: event.created_ms,
            model: event.model,
        },
        GatewayTypedChatStreamEvent::StepFinish(event) => UiRuntimeEvent::StepFinish {
            step_index: event.step_index,
            finished_ms: event.finished_ms,
            usage: event.usage,
            finish_reason: event.finish_reason,
            model: event.model,
        },
        GatewayTypedChatStreamEvent::PostToolRound(_) => UiRuntimeEvent::PostToolRound,
        GatewayTypedChatStreamEvent::Started { .. }
        | GatewayTypedChatStreamEvent::ToolCalls
        | GatewayTypedChatStreamEvent::TodoContinuation
        | GatewayTypedChatStreamEvent::Compaction { .. }
        | GatewayTypedChatStreamEvent::Knowledge
        | GatewayTypedChatStreamEvent::SessionChangeUpdated { .. } => UiRuntimeEvent::NoOp,
        GatewayTypedChatStreamEvent::TurnPersisted {
            session_id,
            message_id,
            parent_message_id,
            cancelled,
        } => UiRuntimeEvent::TurnPersisted { session_id, message_id, parent_message_id, cancelled },
        GatewayTypedChatStreamEvent::Done {
            finish_reason,
            usage,
            message_id,
            parent_message_id,
        } => UiRuntimeEvent::Terminal(terminal_from_done(
            finish_reason,
            usage,
            message_id,
            parent_message_id,
        )),
        GatewayTypedChatStreamEvent::Error(error) => {
            UiRuntimeEvent::Terminal(terminal_from_error_message(error))
        }
        GatewayTypedChatStreamEvent::TodoUpdated { session_id }
        | GatewayTypedChatStreamEvent::QuestionRaised { session_id }
        | GatewayTypedChatStreamEvent::QuestionResolved { session_id } => {
            UiRuntimeEvent::TaskStateChanged { session_id }
        }
        GatewayTypedChatStreamEvent::TitleUpdated { session_id, title } => {
            UiRuntimeEvent::SessionMetadataChanged {
                session_id,
                title: normalize_optional_string(Some(title)),
            }
        }
        GatewayTypedChatStreamEvent::SessionUpdated { session_id, title } => {
            UiRuntimeEvent::SessionMetadataChanged {
                session_id,
                title: normalize_optional_string(title),
            }
        }
        GatewayTypedChatStreamEvent::UsageUpdated { session_id, usage } => {
            UiRuntimeEvent::UsageUpdated { session_id, usage }
        }
        GatewayTypedChatStreamEvent::ModelRecovery(event) => {
            use vw_gateway_client::GatewayModelRecoveryPhase;

            let (label, completed) = match event.phase {
                GatewayModelRecoveryPhase::Waiting => ("模型恢复等待中", false),
                GatewayModelRecoveryPhase::Recovered => ("模型已恢复", true),
                GatewayModelRecoveryPhase::Stopped => ("模型恢复已停止", true),
                GatewayModelRecoveryPhase::Cancelled => ("模型恢复已取消", true),
            };
            UiRuntimeEvent::Message(UiMessage::Progress(UiProgressMessage {
                base: UiMessageBase::new(UiMessageId::local(format!(
                    "model-recovery-{}",
                    event.session_id
                )))
                .with_session_id(event.session_id)
                .with_origin(UiMessageOrigin::Gateway { event_type: "chat.model_recovery".into() }),
                label: format!("{label}：{}；{}", event.reason, event.next_action),
                current: Some(event.attempt),
                total: (event.max_attempts != 0).then_some(event.max_attempts),
                completed,
            }))
        }
        GatewayTypedChatStreamEvent::Unknown { event_type } => {
            UiRuntimeEvent::Unknown { event_type }
        }
    }
}

fn adapt_gateway_content_event(value: &Value) -> UiRuntimeEvent {
    let content = value.get("content").and_then(Value::as_object);
    let external_kind = content
        .and_then(|content| content.get("type"))
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let mut base = content_event_base(value, external_kind);

    if let Some(origin) = value.get("origin").and_then(Value::as_object)
        && origin.get("type").and_then(Value::as_str) == Some("command")
        && let Some(name) = origin.get("name").and_then(Value::as_str).and_then(non_empty)
    {
        base.origin = Some(UiMessageOrigin::Command { name: name.to_string() });
    }

    let message = match external_kind {
        "attachment" => {
            let kind = match content.and_then(|content| content.get("kind")).and_then(Value::as_str)
            {
                Some("image") => UiAttachmentKind::Image,
                Some("link") => UiAttachmentKind::Link,
                Some("pasted_text") => UiAttachmentKind::PastedText,
                Some("resource") => UiAttachmentKind::Resource,
                _ => UiAttachmentKind::File,
            };
            UiMessage::Attachment(UiAttachment {
                base,
                kind,
                name: content_string(content, "name").unwrap_or_else(|| "attachment".to_string()),
                media_type: content_string(content, "media_type"),
                uri: content_string(content, "uri").unwrap_or_default(),
                alt_text: content_string(content, "alt_text"),
                width_px: content
                    .and_then(|content| content.get("width_px"))
                    .and_then(Value::as_u64)
                    .and_then(|value| u32::try_from(value).ok()),
                height_px: content
                    .and_then(|content| content.get("height_px"))
                    .and_then(Value::as_u64)
                    .and_then(|value| u32::try_from(value).ok()),
                size_bytes: content
                    .and_then(|content| content.get("size_bytes"))
                    .and_then(Value::as_u64),
                source: content_string(content, "source"),
                preview: content_string(content, "preview"),
            })
        }
        "progress" => UiMessage::Progress(UiProgressMessage {
            base,
            label: content_string(content, "label").unwrap_or_else(|| "Progress".to_string()),
            current: content.and_then(|content| content.get("current")).and_then(Value::as_u64),
            total: content.and_then(|content| content.get("total")).and_then(Value::as_u64),
            completed: content
                .and_then(|content| content.get("completed"))
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }),
        "compact_boundary" => UiMessage::CompactBoundary(UiCompactBoundary {
            base,
            summary: content_string(content, "summary")
                .unwrap_or_else(|| "Earlier context compacted".to_string()),
            compacted_messages: content
                .and_then(|content| content.get("compacted_messages"))
                .and_then(Value::as_u64)
                .and_then(|count| usize::try_from(count).ok())
                .unwrap_or_default(),
        }),
        _ => UiMessage::Unknown(UiUnknownMessage {
            base,
            external_kind: external_kind.to_string(),
            summary: format!("Unsupported content block: {external_kind}."),
        }),
    };

    UiRuntimeEvent::Message(message)
}

fn content_event_base(value: &Value, external_kind: &str) -> UiMessageBase {
    let message_id = value.get("message_id").and_then(Value::as_str).and_then(non_empty);
    let mut base = match message_id {
        Some(message_id) => UiMessageBase::new(UiMessageId::gateway(message_id)),
        None => UiMessageBase::new(UiMessageId::local(format!("content-{external_kind}"))),
    }
    .with_origin(UiMessageOrigin::Gateway { event_type: "chat.content".to_string() });

    if let Some(parent_id) =
        value.get("parent_message_id").and_then(Value::as_str).and_then(non_empty)
    {
        base = base.with_parent_id(UiMessageId::gateway(parent_id));
    }
    if let Some(created_ms) = value.get("created_ms").and_then(Value::as_u64) {
        base = base.with_created_ms(created_ms);
    }
    base
}

fn content_string(content: Option<&serde_json::Map<String, Value>>, key: &str) -> Option<String> {
    content
        .and_then(|content| content.get(key))
        .and_then(Value::as_str)
        .and_then(non_empty)
        .map(ToOwned::to_owned)
}

fn non_empty(value: &str) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty()).then_some(value)
}

fn terminal_from_done(
    finish_reason: Option<String>,
    usage: Option<GatewayChatUsage>,
    message_id: Option<String>,
    parent_message_id: Option<String>,
) -> UiRuntimeTerminalEvent {
    let finish_reason = normalize_optional_string(finish_reason);
    match classify_terminal_marker(finish_reason.as_deref()) {
        TerminalMarker::Done => {
            UiRuntimeTerminalEvent::Done { finish_reason, usage, message_id, parent_message_id }
        }
        TerminalMarker::Cancelled => UiRuntimeTerminalEvent::Cancelled {
            reason: finish_reason,
            usage,
            message_id,
            parent_message_id,
        },
        TerminalMarker::TimedOut => UiRuntimeTerminalEvent::TimedOut {
            message: finish_reason
                .clone()
                .unwrap_or_else(|| "gateway stream timed out".to_string()),
            usage,
            message_id,
            parent_message_id,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TerminalMarker {
    Done,
    Cancelled,
    TimedOut,
}

fn classify_terminal_marker(value: Option<&str>) -> TerminalMarker {
    let Some(value) = normalize_optional_str_ref(value) else {
        return TerminalMarker::Done;
    };

    let normalized = value.to_ascii_lowercase();
    if contains_terminal_keyword(&normalized, &["timeout", "timed out", "deadline exceeded"]) {
        return TerminalMarker::TimedOut;
    }

    if contains_terminal_keyword(
        &normalized,
        &["cancelled", "canceled", "cancel", "interrupted", "aborted"],
    ) {
        return TerminalMarker::Cancelled;
    }

    TerminalMarker::Done
}

fn normalize_optional_string(value: Option<String>) -> Option<String> {
    value.map(|value| value.trim().to_string()).filter(|value| !value.is_empty())
}

fn normalize_optional_str_ref(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

pub(crate) fn contains_terminal_keyword(value: &str, keywords: &[&str]) -> bool {
    keywords.iter().any(|keyword| value.contains(keyword))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) enum CollaborationFrame {
    Change(vw_api_session::CollaborationDelta),
    Chat(UiRuntimeEvent),
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn adapt_collaboration_frame(
    event: GatewayChatStreamEvent,
) -> Result<CollaborationFrame, &'static str> {
    match vw_gateway_client::decode_collaboration_event(&event)? {
        Some(delta) => Ok(CollaborationFrame::Change(delta)),
        None => Ok(CollaborationFrame::Chat(adapt_gateway_stream_event(event))),
    }
}
