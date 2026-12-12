use super::*;

#[test]
fn context_window_overflow_error_detector_matches_known_messages() {
    let overflow_err = anyhow::anyhow!(
        "OpenAI Codex stream error: Your input exceeds the context window of this model."
    );
    assert!(is_context_window_overflow_error(&overflow_err));

    let other_err = anyhow::anyhow!("OpenAI Codex API error (502 Bad Gateway): error code: 502");
    assert!(!is_context_window_overflow_error(&other_err));
}

#[test]
fn memory_context_skip_rules_exclude_history_blobs() {
    assert!(should_skip_memory_context_entry("telegram_123_history", r#"[{"role":"user"}]"#));
    assert!(should_skip_memory_context_entry("assistant_resp_legacy", "fabricated memory"));
    assert!(!should_skip_memory_context_entry("telegram_123_45", "hi"));
}

#[test]
fn normalize_cached_channel_turns_merges_consecutive_user_turns() {
    let turns = vec![ChatMessage::user("forwarded content"), ChatMessage::user("summarize this")];

    let normalized = normalize_cached_channel_turns(turns);

    assert_eq!(normalized.len(), 1);
    assert_eq!(normalized[0].role, "user");
    assert!(normalized[0].content.contains("forwarded content"));
    assert!(normalized[0].content.contains("summarize this"));
}

#[test]
fn normalize_cached_channel_turns_merges_consecutive_assistant_turns() {
    let turns = vec![
        ChatMessage::user("first user"),
        ChatMessage::assistant("assistant part 1"),
        ChatMessage::assistant("assistant part 2"),
        ChatMessage::user("next user"),
    ];

    let normalized = normalize_cached_channel_turns(turns);

    assert_eq!(normalized.len(), 3);
    assert_eq!(normalized[0].role, "user");
    assert_eq!(normalized[1].role, "assistant");
    assert_eq!(normalized[2].role, "user");
    assert!(normalized[1].content.contains("assistant part 1"));
    assert!(normalized[1].content.contains("assistant part 2"));
}

#[test]
fn normalize_preserves_failure_marker_after_orphan_user_turn() {
    let turns = vec![
        ChatMessage::user("download something from GitHub"),
        ChatMessage::assistant("[Task failed — not continuing this request]"),
        ChatMessage::user("what is WAL?"),
    ];

    let normalized = normalize_cached_channel_turns(turns);

    assert_eq!(normalized.len(), 3);
    assert_eq!(normalized[0].role, "user");
    assert_eq!(normalized[1].role, "assistant");
    assert!(normalized[1].content.contains("Task failed"));
    assert_eq!(normalized[2].role, "user");
    assert_eq!(normalized[2].content, "what is WAL?");
}

#[test]
fn normalize_preserves_timeout_marker_after_orphan_user_turn() {
    let turns = vec![
        ChatMessage::user("run a long task"),
        ChatMessage::assistant("[Task timed out — not continuing this request]"),
        ChatMessage::user("next question"),
    ];

    let normalized = normalize_cached_channel_turns(turns);

    assert_eq!(normalized.len(), 3);
    assert_eq!(normalized[1].role, "assistant");
    assert!(normalized[1].content.contains("Task timed out"));
    assert_eq!(normalized[2].content, "next question");
}

#[test]
fn normalize_merges_consecutive_user_turns_simple() {
    let turns = vec![ChatMessage::user("hello"), ChatMessage::user("world")];

    let result = normalize_cached_channel_turns(turns);

    assert_eq!(result.len(), 1);
    assert_eq!(result[0].role, "user");
    assert_eq!(result[0].content, "hello\n\nworld");
}

#[test]
fn normalize_preserves_strict_alternation() {
    let turns =
        vec![ChatMessage::user("hello"), ChatMessage::assistant("hi"), ChatMessage::user("bye")];

    let result = normalize_cached_channel_turns(turns);

    assert_eq!(result.len(), 3);
    assert_eq!(result[0].content, "hello");
    assert_eq!(result[1].content, "hi");
    assert_eq!(result[2].content, "bye");
}

#[test]
fn normalize_merges_multiple_consecutive_user_turns() {
    let turns = vec![ChatMessage::user("a"), ChatMessage::user("b"), ChatMessage::user("c")];

    let result = normalize_cached_channel_turns(turns);

    assert_eq!(result.len(), 1);
    assert_eq!(result[0].role, "user");
    assert_eq!(result[0].content, "a\n\nb\n\nc");
}

#[test]
fn normalize_empty_input() {
    let result = normalize_cached_channel_turns(vec![]);

    assert!(result.is_empty());
}
