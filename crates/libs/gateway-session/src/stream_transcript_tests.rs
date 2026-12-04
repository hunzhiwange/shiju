use super::*;

fn empty_session() -> ChatSession {
    ChatSession {
        id: "session".into(),
        title: String::new(),
        messages: Vec::new(),
        message_ids: Vec::new(),
        calls: Vec::new(),
        steps: Vec::new(),
        created_ms: 1,
        updated_ms: 1,
    }
}

fn assistant(content: &str) -> ChatMessage {
    transcript_message(ChatRole::Assistant, content.to_owned())
}

#[test]
fn stream_ids_order_the_prompt_before_its_reply_for_history_reset() {
    let ids = super::super::preallocate_stream_turn_message_ids().unwrap();
    assert!(ids.user_id < ids.assistant_id);
}

#[test]
fn appended_turn_is_idempotent_and_keeps_anonymous_history() {
    let mut session = empty_session();
    session.messages =
        vec![transcript_message(ChatRole::User, "repeat".into()), assistant("answer")];
    session.message_ids = vec![None, None];
    let ids = StreamTurnMessageIds::new("assistant-current", "user-current");
    let transcript = StreamTranscript::default();
    for _ in 0..2 {
        transcript.append_turn(&mut session, &ids, "repeat", assistant("answer")).unwrap();
    }
    assert_eq!(session.messages.len(), 4);
    assert_eq!(session.messages[..2], session.messages[2..]);
    assert_eq!(session.message_ids, vec![None, None, Some(ids.user_id), Some(ids.assistant_id)]);
}

#[test]
fn appended_turn_keeps_status_cards_and_attaches_id_to_final_assistant_fragment() {
    let mut session = empty_session();
    let ids = StreamTurnMessageIds::new("assistant-current", "user-current");
    let mut transcript = StreamTranscript::default();
    transcript.record(&StreamEvent::TodoContinuation, "前半段".len());
    transcript.record(&StreamEvent::Compaction { phase: CompactionPhase::Started }, "前半段".len());
    transcript.record(
        &StreamEvent::Compaction { phase: CompactionPhase::Completed },
        "前半段后半段".len(),
    );
    transcript.record(&StreamEvent::TodoContinuation, "前半段后半段".len());
    transcript.append_turn(&mut session, &ids, "question", assistant("前半段后半段")).unwrap();
    assert_eq!(
        session
            .messages
            .iter()
            .map(|message| (message.role, message.content.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (ChatRole::User, "question"),
            (ChatRole::Assistant, "前半段"),
            (ChatRole::System, TODO_CONTINUATION_TEXT),
            (ChatRole::System, COMPACTION_COMPLETED_TEXT),
            (ChatRole::Assistant, "后半段"),
            (ChatRole::System, TODO_CONTINUATION_TEXT),
        ],
    );
    assert_eq!(
        session.message_ids,
        vec![Some(ids.user_id), None, None, None, Some(ids.assistant_id), None]
    );
}

#[test]
fn cancelled_compaction_before_text_keeps_the_initial_assistant_identity() {
    let mut session = empty_session();
    let ids = StreamTurnMessageIds::new("assistant-current", "user-current");
    let mut transcript = StreamTranscript::default();
    transcript.record(&StreamEvent::Compaction { phase: CompactionPhase::Started }, 0);
    transcript.record(&StreamEvent::Error("cancelled".into()), 0);
    transcript.append_turn(&mut session, &ids, "question", assistant("")).unwrap();
    assert_eq!(session.messages.len(), 3);
    assert_eq!(session.messages[1], assistant(""));
    assert_eq!(session.messages[2].content, COMPACTION_CANCELLED_TEXT);
    assert_eq!(session.message_ids, vec![Some(ids.user_id), Some(ids.assistant_id), None]);
}

#[test]
fn resumed_turn_reuses_the_persisted_user_on_commit_and_replay() {
    let mut session = empty_session();
    let ids = StreamTurnMessageIds::new("assistant-original", "user-original");
    let transcript = StreamTranscript::default();
    transcript.append_turn(&mut session, &ids, "question", assistant("partial")).unwrap();
    let mut resume_ids = StreamTurnMessageIds::new("assistant-resumed", ids.user_id);
    resume_ids.append_user = false;
    for _ in 0..2 {
        transcript.append_turn(&mut session, &resume_ids, "", assistant("more")).unwrap();
    }
    assert_eq!(session.messages.len(), 3);
    assert_eq!(session.messages[1], assistant("partial"));
    assert_eq!(session.messages[2], assistant("more"));
    assert_eq!(
        session.message_ids,
        vec![Some(resume_ids.user_id), Some(ids.assistant_id), Some(resume_ids.assistant_id)]
    );
}
