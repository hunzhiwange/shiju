use super::super::history::Transcript;
use super::{Started, Turn};
use session_ui_types::{ChatMessage, ChatRole, SessionMessageRecord};

fn record(seq_no: u64, id: &str, role: ChatRole, content: &str) -> SessionMessageRecord {
    SessionMessageRecord {
        seq_no,
        message_id: Some(id.into()),
        message: ChatMessage {
            role,
            content: content.into(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        },
    }
}

#[test]
fn streaming_assistant_stays_between_its_user_message_and_the_queue() {
    let queued = Transcript::from_records(vec![
        record(0, "previous", ChatRole::Assistant, "previous reply"),
        record(1, "pending-current", ChatRole::User, "continue"),
        record(2, "pending-next", ChatRole::User, "continue"),
    ]);
    let turn = Turn::new(
        2,
        1,
        Started {
            message_id: "assistant".into(),
            parent_message_id: "user".into(),
            preview_id: Some("pending-current".into()),
            query: "continue".into(),
            model: None,
            started_ms: 50,
        },
    );

    let streaming = Transcript::with_live(Some(&queued), &turn).expect("live turn");
    let ids = streaming.ids.iter().map(Option::as_deref).collect::<Vec<_>>();
    assert_eq!(ids, [Some("previous"), Some("user"), Some("assistant"), Some("pending-next")]);

    let committed = Transcript::from_records(vec![
        record(0, "previous", ChatRole::Assistant, "previous reply"),
        record(1, "user", ChatRole::User, "continue"),
        record(2, "assistant", ChatRole::Assistant, "finished"),
        record(3, "pending-next", ChatRole::User, "continue"),
    ]);
    assert!(Transcript::with_live(Some(&committed), &turn).is_none());
}
