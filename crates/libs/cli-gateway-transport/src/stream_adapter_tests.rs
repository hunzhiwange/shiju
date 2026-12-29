use super::stream_adapter::{adapt_gateway_stream_event, terminal_from_error_message};
use cli_interaction_model::{UiMessage, UiRuntimeEvent, UiRuntimeTerminalEvent};
use serde_json::json;
use vw_gateway_client::GatewayChatStreamEvent;

#[test]
fn model_recovery_reports_progress_without_ending_the_turn() {
    for (phase, completed) in
        [("waiting", false), ("recovered", true), ("stopped", true), ("cancelled", true)]
    {
        let event = GatewayChatStreamEvent::Other(json!({
            "type": "chat.model_recovery", "session_id": "session-recovery",
            "attempt": 1, "max_attempts": 3, "wait_ms": 500,
            "phase": phase, "reason": "模型不可用", "next_action": "检查模型配置"
        }));
        let UiRuntimeEvent::Message(UiMessage::Progress(progress)) =
            adapt_gateway_stream_event(event)
        else {
            panic!("recovery must remain a progress event: {phase}");
        };
        assert_eq!(progress.completed, completed);
        assert_eq!(progress.current, Some(1));
        assert_eq!(progress.total, Some(3));
        assert!(progress.label.contains("检查模型配置"));
    }
}

#[test]
fn known_gateway_chat_lifecycle_events_do_not_produce_unknown_runtime_events() {
    let persisted = adapt_gateway_stream_event(GatewayChatStreamEvent::Other(json!({
        "type": "chat.failed_turn_persisted",
        "session_id": "ses-1",
        "message_id": "msg-assistant",
        "parent_message_id": "msg-user"
    })));
    assert_eq!(
        persisted,
        UiRuntimeEvent::TurnPersisted {
            session_id: Some("ses-1".into()),
            message_id: Some("msg-assistant".into()),
            parent_message_id: Some("msg-user".into()),
            cancelled: false,
        }
    );

    for event_type in [
        "chat.started",
        "chat.tool_calls",
        "chat.todo_continuation",
        "chat.compaction",
        "chat.knowledge_sources",
        "chat.knowledge_retrieval",
        "chat.knowledge_index",
        "chat.session_change_updated",
    ] {
        assert_eq!(
            adapt_gateway_stream_event(GatewayChatStreamEvent::Other(json!({
                "type": event_type,
                "session_id": "ses-1"
            }))),
            UiRuntimeEvent::NoOp,
            "{event_type}"
        );
    }
}

#[test]
fn assistant_error_json_unwraps_human_readable_message() {
    let api_error = json!({
        "name": "APIError",
        "message": "Invalid status code: 403 Forbidden",
        "status_code": 403,
        "is_retryable": false,
        "response_body": "API error: Some(403) - Invalid status code: 403 Forbidden (subscription cancelled)",
        "metadata": {
            "source": "aisdk",
            "raw_error": "API error: Some(403) - Invalid status code: 403 Forbidden"
        }
    })
    .to_string();
    assert_eq!(
        terminal_from_error_message(api_error),
        UiRuntimeTerminalEvent::Error("Invalid status code: 403 Forbidden".into())
    );

    let aborted = json!({
        "name": "MessageAbortedError",
        "message": "aborted"
    })
    .to_string();
    assert_eq!(
        terminal_from_error_message(aborted),
        UiRuntimeTerminalEvent::Cancelled {
            reason: Some("aborted".into()),
            usage: None,
            message_id: None,
            parent_message_id: None,
        }
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn collab_24_decode_before_normalization_and_reject_malformed_frames() {
    use super::stream_adapter::{CollaborationFrame, adapt_collaboration_frame};
    let frame = GatewayChatStreamEvent::Other(json!({"type":"chat.collaboration"}));
    assert!(adapt_collaboration_frame(frame).is_err());
    let text = GatewayChatStreamEvent::Delta(r#"{"type":"chat.collaboration"}"#.into());
    assert!(matches!(
        adapt_collaboration_frame(text),
        Ok(CollaborationFrame::Chat(UiRuntimeEvent::Delta(_)))
    ));
}
