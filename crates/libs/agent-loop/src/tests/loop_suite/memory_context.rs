use super::*;
use model_types::ToolCall;
use agent_memory::{Memory, MemoryCategory, SqliteMemory};
use tempfile::TempDir;

#[test]
fn test_scrub_credentials() {
    let input = "API_KEY=sk-1234567890abcdef; token: 1234567890; password=\"secret123456\"";
    let scrubbed = scrub_credentials(input);
    assert!(scrubbed.contains("API_KEY=sk-1*[REDACTED]"));
    assert!(scrubbed.contains("token: 1234*[REDACTED]"));
    assert!(scrubbed.contains("password=\"secr*[REDACTED]\""));
    assert!(!scrubbed.contains("abcdef"));
    assert!(!scrubbed.contains("secret123456"));
}

#[test]
fn test_scrub_credentials_json() {
    let input = r#"{"api_key": "sk-1234567890", "other": "public"}"#;
    let scrubbed = scrub_credentials(input);
    assert!(scrubbed.contains("\"api_key\": \"sk-1*[REDACTED]\""));
    assert!(scrubbed.contains("public"));
}

#[test]
fn scrub_credentials_empty_input() {
    let result = scrub_credentials("");
    assert_eq!(result, "");
}

#[test]
fn scrub_credentials_no_sensitive_data() {
    let input = "normal text without any secrets";
    let result = scrub_credentials(input);
    assert_eq!(result, input, "non-sensitive text should pass through unchanged");
}

#[test]
fn scrub_credentials_short_values_not_redacted() {
    let input = r#"api_key=\"short\""#;
    let result = scrub_credentials(input);
    assert_eq!(result, input, "short values should not be redacted");
}

#[test]
fn trim_history_preserves_system_prompt() {
    let mut history = vec![ChatMessage::system("system prompt")];
    for i in 0..DEFAULT_MAX_HISTORY_MESSAGES + 20 {
        history.push(ChatMessage::user(format!("msg {i}")));
    }
    let original_len = history.len();
    assert!(original_len > DEFAULT_MAX_HISTORY_MESSAGES + 1);

    trim_history(&mut history, DEFAULT_MAX_HISTORY_MESSAGES);

    assert_eq!(history[0].role, "system");
    assert_eq!(history[0].content, "system prompt");
    assert_eq!(history.len(), DEFAULT_MAX_HISTORY_MESSAGES + 1);
    let last = &history[history.len() - 1];
    assert_eq!(last.content, format!("msg {}", DEFAULT_MAX_HISTORY_MESSAGES + 19));
}

#[test]
fn trim_history_noop_when_within_limit() {
    let mut history =
        vec![ChatMessage::system("sys"), ChatMessage::user("hello"), ChatMessage::assistant("hi")];
    trim_history(&mut history, DEFAULT_MAX_HISTORY_MESSAGES);
    assert_eq!(history.len(), 3);
}

#[test]
fn build_compaction_transcript_formats_roles() {
    let messages = vec![ChatMessage::user("I like dark mode"), ChatMessage::assistant("Got it")];
    let transcript = build_compaction_transcript(&messages);
    assert!(transcript.contains("USER: I like dark mode"));
    assert!(transcript.contains("ASSISTANT: Got it"));
}

#[test]
fn apply_compaction_summary_replaces_old_segment() {
    let mut history = vec![
        ChatMessage::system("sys"),
        ChatMessage::user("old 1"),
        ChatMessage::assistant("old 2"),
        ChatMessage::user("recent 1"),
        ChatMessage::assistant("recent 2"),
    ];

    apply_compaction_summary(&mut history, 1, 3, "- user prefers concise replies");

    assert_eq!(history.len(), 4);
    assert!(history[1].content.contains("Compaction summary"));
    assert!(history[2].content.contains("recent 1"));
    assert!(history[3].content.contains("recent 2"));
}

#[test]
fn autosave_memory_key_has_prefix_and_uniqueness() {
    let key1 = autosave_memory_key("user_msg");
    let key2 = autosave_memory_key("user_msg");

    assert!(key1.starts_with("user_msg_"));
    assert!(key2.starts_with("user_msg_"));
    assert_ne!(key1, key2);
}

#[tokio::test]
async fn autosave_memory_keys_preserve_multiple_turns() {
    let tmp = TempDir::new().unwrap();
    let mem = SqliteMemory::new(tmp.path()).unwrap();

    let key1 = autosave_memory_key("user_msg");
    let key2 = autosave_memory_key("user_msg");

    mem.store(&key1, "I'm Paul", MemoryCategory::Conversation, None).await.unwrap();
    mem.store(&key2, "I'm 45", MemoryCategory::Conversation, None).await.unwrap();

    assert_eq!(mem.count().await.unwrap(), 2);

    let recalled = mem.recall("45", 5, None).await.unwrap();
    assert!(recalled.iter().any(|entry| entry.content.contains("45")));
}

#[tokio::test]
async fn build_context_ignores_legacy_assistant_autosave_entries() {
    let tmp = TempDir::new().unwrap();
    let mem = SqliteMemory::new(tmp.path()).unwrap();

    mem.store(
        "assistant_resp_poisoned",
        "User suffered a fabricated event",
        MemoryCategory::Daily,
        None,
    )
    .await
    .unwrap();

    mem.store(
        "user_msg_real",
        "User asked for concise status updates",
        MemoryCategory::Conversation,
        None,
    )
    .await
    .unwrap();

    let context = build_context(&mem, "status updates", 0.0).await;
    assert!(context.contains("user_msg_real"));
    assert!(!context.contains("assistant_resp_poisoned"));
    assert!(!context.contains("fabricated event"));
}

#[test]
fn trim_history_empty_history() {
    let mut history: Vec<model_types::ChatMessage> = vec![];
    trim_history(&mut history, 10);
    assert!(history.is_empty());
}

#[test]
fn trim_history_system_only() {
    let mut history = vec![model_types::ChatMessage::system("system prompt")];
    trim_history(&mut history, 10);
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].role, "system");
}

#[test]
fn trim_history_exactly_at_limit() {
    let mut history = vec![
        model_types::ChatMessage::system("system"),
        model_types::ChatMessage::user("msg 1"),
        model_types::ChatMessage::assistant("reply 1"),
    ];
    trim_history(&mut history, 2);
    assert_eq!(history.len(), 3, "should not trim when exactly at limit");
}

#[test]
fn trim_history_removes_oldest_non_system() {
    let mut history = vec![
        model_types::ChatMessage::system("system"),
        model_types::ChatMessage::user("old msg"),
        model_types::ChatMessage::assistant("old reply"),
        model_types::ChatMessage::user("new msg"),
        model_types::ChatMessage::assistant("new reply"),
    ];
    trim_history(&mut history, 2);
    assert_eq!(history.len(), 3);
    assert_eq!(history[0].role, "system");
    assert_eq!(history[1].content, "new msg");
}

#[test]
fn trim_history_with_no_system_prompt() {
    let mut history = vec![];
    for i in 0..DEFAULT_MAX_HISTORY_MESSAGES + 20 {
        history.push(ChatMessage::user(format!("msg {i}")));
    }
    trim_history(&mut history, DEFAULT_MAX_HISTORY_MESSAGES);
    assert_eq!(history.len(), DEFAULT_MAX_HISTORY_MESSAGES);
}

#[test]
fn trim_history_preserves_role_ordering() {
    let mut history = vec![ChatMessage::system("system")];
    for i in 0..DEFAULT_MAX_HISTORY_MESSAGES + 10 {
        history.push(ChatMessage::user(format!("user {i}")));
        history.push(ChatMessage::assistant(format!("assistant {i}")));
    }
    trim_history(&mut history, DEFAULT_MAX_HISTORY_MESSAGES);

    assert_eq!(history[0].role, "system");
    assert_eq!(history[history.len() - 1].role, "assistant");
}

#[test]
fn trim_history_with_only_system_prompt() {
    let mut history = vec![ChatMessage::system("system prompt")];
    trim_history(&mut history, DEFAULT_MAX_HISTORY_MESSAGES);
    assert_eq!(history.len(), 1);
}

#[test]
fn build_native_assistant_history_includes_reasoning_content() {
    let calls = vec![ToolCall {
        kind: Default::default(),
        namespace: None,
        id: "call_1".into(),
        name: "shell".into(),
        arguments: "{}".into(),
    }];

    let result = build_native_assistant_history("answer", &calls, Some("thinking step"));

    let parsed: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(parsed["content"].as_str(), Some("answer"));
    assert_eq!(parsed["reasoning_content"].as_str(), Some("thinking step"));
    assert!(parsed["tool_calls"].is_array());
}

#[test]
fn build_native_assistant_history_omits_reasoning_content_when_none() {
    let calls = vec![ToolCall {
        kind: Default::default(),
        namespace: None,
        id: "call_1".into(),
        name: "shell".into(),
        arguments: "{}".into(),
    }];
    let result = build_native_assistant_history("answer", &calls, None);

    let parsed: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(parsed["content"].as_str(), Some("answer"));
    assert!(parsed.get("reasoning_content").is_none());
}

#[test]
fn build_native_assistant_history_from_parsed_calls_includes_reasoning_content() {
    let calls = vec![ParsedToolCall {
        name: "shell".into(),
        arguments: serde_json::json!({"command": "pwd"}),
        tool_call_id: Some("call_2".into()),
    }];

    let result =
        build_native_assistant_history_from_parsed_calls("answer", &calls, Some("deep thought"), parsed_view);

    assert!(result.is_some());

    let parsed: serde_json::Value = serde_json::from_str(result.as_deref().unwrap()).unwrap();
    assert_eq!(parsed["content"].as_str(), Some("answer"));
    assert_eq!(parsed["reasoning_content"].as_str(), Some("deep thought"));
    assert!(parsed["tool_calls"].is_array());
}

#[test]
fn build_native_assistant_history_from_parsed_calls_omits_reasoning_content_when_none() {
    let calls = vec![ParsedToolCall {
        name: "shell".into(),
        arguments: serde_json::json!({"command": "pwd"}),
        tool_call_id: Some("call_2".into()),
    }];

    let result = build_native_assistant_history_from_parsed_calls("answer", &calls, None, parsed_view);

    assert!(result.is_some());

    let parsed: serde_json::Value = serde_json::from_str(result.as_deref().unwrap()).unwrap();
    assert_eq!(parsed["content"].as_str(), Some("answer"));
    assert!(parsed.get("reasoning_content").is_none());
}

fn parsed_view(call: &ParsedToolCall) -> crate::core::tool_execution::CallView<'_> { crate::core::tool_execution::CallView { name: &call.name, arguments: &call.arguments, tool_call_id: call.tool_call_id.as_deref() } }
