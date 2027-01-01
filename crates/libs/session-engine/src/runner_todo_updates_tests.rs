use model_types as llm;
use session_port::ui_types as models;
use tool_types::todo_ids::{TODO_WRITE_TOOL_ALIAS, TODO_WRITE_TOOL_ID};

fn llm_step(
    usage: models::TokenUsage,
    reasoning_content: &str,
    tool_calls: Vec<llm::ToolCall>,
) -> crate::llm_step::LlmStep {
    crate::llm_step::LlmStep {
        usage,
        finish_reason: Some("tool_calls".to_string()),
        reasoning_content: reasoning_content.to_string(),
        text: String::new(),
        tool_calls,
        full_messages: Vec::new(),
    }
}

fn tool_call(id: &str, name: &str, arguments: &str) -> llm::ToolCall {
    llm::ToolCall {
        kind: Default::default(),
        namespace: None,
        id: id.to_string(),
        name: name.to_string(),
        arguments: arguments.to_string(),
    }
}

#[test]
fn apply_todo_update_step_accumulates_usage_and_stops_without_tool_calls() {
    let mut usage = models::TokenUsage {
        input_tokens: 10,
        output_tokens: 20,
        cached_tokens: 30,
        reasoning_tokens: 40,
    };
    let mut llm_messages = vec![serde_json::json!({ "role": "user", "content": "done" })];
    let step = llm_step(
        models::TokenUsage {
            input_tokens: 1,
            output_tokens: 2,
            cached_tokens: 3,
            reasoning_tokens: 4,
        },
        "unused reasoning",
        Vec::new(),
    );

    let updated = super::apply_todo_update_step(&mut llm_messages, &mut usage, step, |_| {
        panic!("empty tool calls must not execute a tool")
    });

    assert!(!updated);
    assert_eq!(
        usage,
        models::TokenUsage {
            input_tokens: 11,
            output_tokens: 22,
            cached_tokens: 33,
            reasoning_tokens: 44,
        }
    );
    assert_eq!(llm_messages.len(), 1);
}

#[test]
fn automatic_updates_skip_foreign_calls_and_plan_replacements_without_orphaned_history() {
    let mut usage = models::TokenUsage::default();
    let mut llm_messages = Vec::new();
    let step = llm_step(
        models::TokenUsage::default(),
        "checked progress",
        vec![
            tool_call("call-read", "read", r#"{"path":"notes.md"}"#),
            tool_call("replace", TODO_WRITE_TOOL_ID, r#"{"todos":[]}"#),
            tool_call(
                "rename",
                TODO_WRITE_TOOL_ID,
                r#"{"merge":true,"todos":[{"id":1,"content":"other","status":"completed"}]}"#,
            ),
        ],
    );

    let updated = super::apply_todo_update_step(&mut llm_messages, &mut usage, step, |_| {
        panic!("non-todowrite calls must be filtered")
    });

    assert!(!updated);
    assert!(llm_messages.is_empty());
}

#[test]
fn apply_todo_update_step_executes_only_todowrite_alias_and_records_result() {
    let mut usage = models::TokenUsage::default();
    let mut llm_messages = Vec::new();
    let step = llm_step(
        models::TokenUsage {
            input_tokens: 5,
            output_tokens: 6,
            cached_tokens: 7,
            reasoning_tokens: 8,
        },
        "update the completed item",
        vec![
            tool_call("call-read", "read", r#"{"path":"notes.md"}"#),
            tool_call(
                "call-todo",
                TODO_WRITE_TOOL_ALIAS,
                r#"{"todos":[{"id":"1","status":"completed"}],"merge":true}"#,
            ),
        ],
    );
    let mut executed = Vec::new();

    let updated = super::apply_todo_update_step(&mut llm_messages, &mut usage, step, |call| {
        executed.push((call.name.clone(), call.arguments.clone()));
        "todo updated".to_string()
    });

    assert!(updated);
    assert_eq!(executed.len(), 1);
    assert_eq!(executed[0].0, TODO_WRITE_TOOL_ALIAS);
    assert!(executed[0].1.contains("completed"));
    assert_eq!(usage.input_tokens, 5);
    assert_eq!(usage.output_tokens, 6);
    assert_eq!(usage.cached_tokens, 7);
    assert_eq!(usage.reasoning_tokens, 8);
    assert_eq!(llm_messages.len(), 2);
    assert_eq!(llm_messages[0]["tool_calls"].as_array().unwrap().len(), 1);
    assert_eq!(llm_messages[0]["tool_calls"][0]["id"], "call-todo");
    assert_eq!(llm_messages[1]["role"], "tool");
    assert_eq!(llm_messages[1]["tool_call_id"], "call-todo");
    assert_eq!(llm_messages[1]["content"], "todo updated");
}

#[test]
fn apply_todo_update_step_preserves_empty_todowrite_result() {
    let mut usage = models::TokenUsage::default();
    let mut llm_messages = Vec::new();
    let step = llm_step(
        models::TokenUsage::default(),
        "",
        vec![tool_call(
            "call-todo",
            TODO_WRITE_TOOL_ID,
            r#"{"merge":true,"todos":[{"id":1,"status":"blocked"}]}"#,
        )],
    );

    let updated =
        super::apply_todo_update_step(&mut llm_messages, &mut usage, step, |_| String::new());

    assert!(updated);
    assert_eq!(llm_messages.len(), 2);
    assert_eq!(llm_messages[1]["tool_call_id"], "call-todo");
    assert_eq!(llm_messages[1]["content"], "");
}

#[test]
fn apply_todo_update_step_executes_multiple_todowrites_in_order() {
    let mut usage = models::TokenUsage::default();
    let mut llm_messages = Vec::new();
    let step = llm_step(
        models::TokenUsage::default(),
        "update both items",
        vec![
            tool_call(
                "call-first",
                TODO_WRITE_TOOL_ID,
                r#"{"merge":true,"todos":[{"id":"1","status":"completed"}]}"#,
            ),
            tool_call("call-read", "read", r#"{"path":"notes.md"}"#),
            tool_call(
                "call-second",
                TODO_WRITE_TOOL_ALIAS,
                r#"{"merge":true,"todos":[{"id":"2","status":"blocked"}]}"#,
            ),
        ],
    );
    let mut executed = Vec::new();

    let updated = super::apply_todo_update_step(&mut llm_messages, &mut usage, step, |call| {
        executed.push(call.id.clone());
        format!("updated {}", call.id)
    });

    assert!(updated);
    assert_eq!(executed, vec!["call-first", "call-second"]);
    assert_eq!(llm_messages.len(), 3);
    assert_eq!(llm_messages[1]["tool_call_id"], "call-first");
    assert_eq!(llm_messages[1]["content"], "updated call-first");
    assert_eq!(llm_messages[2]["tool_call_id"], "call-second");
    assert_eq!(llm_messages[2]["content"], "updated call-second");
}

#[test]
fn inject_todo_update_reminder_appends_to_trailing_tool_message_and_is_idempotent() {
    let mut llm_messages = vec![
        serde_json::json!({ "role": "user", "content": "inspect repo" }),
        serde_json::json!({ "role": "tool", "tool_call_id": "call-1", "content": "file body" }),
    ];

    assert!(super::inject_todo_update_reminder(&mut llm_messages));
    assert_eq!(llm_messages.len(), 2);
    let content = llm_messages[1]["content"].as_str().expect("tool content should remain string");
    assert!(content.starts_with("file body\n\n"));
    assert!(content.ends_with(super::TODO_UPDATE_SYSTEM_REMINDER));

    let after_first = content.to_string();
    assert!(!super::inject_todo_update_reminder(&mut llm_messages));
    assert_eq!(llm_messages.len(), 2);
    assert_eq!(llm_messages[1]["content"], after_first);
}

#[test]
fn inject_todo_update_reminder_appends_user_message_when_no_trailing_tool_message() {
    let mut llm_messages = vec![serde_json::json!({ "role": "assistant", "content": "working" })];

    assert!(super::inject_todo_update_reminder(&mut llm_messages));
    assert_eq!(llm_messages.len(), 2);
    assert_eq!(llm_messages[1]["role"], "user");
    assert_eq!(llm_messages[1]["content"], super::TODO_UPDATE_SYSTEM_REMINDER);

    assert!(!super::inject_todo_update_reminder(&mut llm_messages));
    assert_eq!(llm_messages.len(), 2);
}
