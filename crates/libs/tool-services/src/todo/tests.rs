use super::*;
use tool_types::Tool;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};

fn session(name: &str) -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    format!("todo-mod-test-{name}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

#[test]
fn read_tool_spec_is_read_only_and_strict() {
    let tool = TodoReadTool::new("session".to_string());
    let spec = tool.spec();

    assert_eq!(tool.name(), "todoread");
    assert_eq!(spec.id, "TodoRead");
    assert_eq!(spec.aliases, vec!["todoread"]);
    assert!(spec.read_only);
    assert!(!spec.destructive);
    assert!(spec.concurrency_safe);
    assert!(spec.strict);
    assert_eq!(tool.parameters_schema(), json!({"type": "object", "properties": {}}));
}

#[test]
fn write_tool_spec_is_actionable_and_strict() {
    let tool = TodoWriteTool::new("session".to_string());
    let spec = tool.spec();

    assert_eq!(tool.name(), "todowrite");
    assert_eq!(spec.id, "TodoWrite");
    assert_eq!(spec.aliases, vec!["todowrite"]);
    assert!(!spec.read_only);
    assert!(!spec.destructive);
    assert!(!spec.concurrency_safe);
    assert!(spec.strict);
    assert_eq!(tool.parameters_schema()["required"], json!(["todos"]));
    assert_eq!(
        tool.parameters_schema()["properties"]["todos"]["items"]["properties"]["status"]["enum"],
        json!(["pending", "in_progress", "blocked", "completed", "cancelled"])
    );
}

#[test]
fn write_rejects_empty_input() {
    let ctx = session("empty-input");

    assert!(write_for_session("   ", &ctx).is_err());
}

#[test]
fn write_rejects_malformed_json() {
    let ctx = session("bad-json");
    let err = write_for_session("{", &ctx).expect_err("malformed json should fail");

    assert!(err.to_string().contains("EOF"));
}

#[test]
fn write_rejects_missing_todos() {
    let ctx = session("missing-todos");
    let err = write_for_session(r#"{"merge":true}"#, &ctx).expect_err("todos is required");

    assert!(err.to_string().contains("todos"));
}

#[test]
fn write_then_read_round_trips_pretty_json() {
    let ctx = session("round-trip");

    let output = write_for_session(
        r#"{"todos":[{"id":1,"content":" ship ","status":"pending","priority":"high"}]}"#,
        &ctx,
    )
    .expect("write succeeds");
    let read_output = read_for_session(&ctx).expect("read succeeds");

    assert!(output.contains("\"content\": \"ship\""));
    assert_eq!(serde_json::from_str::<Value>(&read_output).unwrap()[0]["content"], "ship");
}

#[tokio::test]
async fn read_tool_call_returns_structured_todos() {
    let session = session("read-call");
    let ctx = session.clone();
    write_for_session(r#"{"todos":[{"id":"a","content":"plan"}]}"#, &ctx).expect("seed succeeds");

    let result = TodoReadTool::new(session).call(json!({})).await.expect("call succeeds");

    assert!(result.is_success());
    assert_eq!(result.data["todos"][0]["content"], "plan");
    assert_eq!(result.render_hint.unwrap().metadata["count"], 1);
    assert_eq!(result.content_blocks.len(), 1);
    assert!(result.model_result.as_str().unwrap().contains("\"content\": \"plan\""));
}

#[tokio::test]
async fn read_tool_execute_returns_legacy_result() {
    let session = session("read-execute");
    let ctx = session.clone();
    write_for_session(r#"{"todos":[{"content":"review"}]}"#, &ctx).expect("seed succeeds");

    let result = TodoReadTool::new(session).execute(json!({})).await.expect("execute succeeds");

    assert!(result.success);
    assert!(result.output.contains("\"content\": \"review\""));
    assert_eq!(result.error, None);
}

#[tokio::test]
async fn write_tool_call_reports_previous_and_next_todos() {
    let session = session("write-call");
    let ctx = session.clone();
    write_for_session(r#"{"todos":[{"id":"old","content":"old task"}]}"#, &ctx).expect("seed succeeds");

    let result = TodoWriteTool::new(session)
        .call(json!({"todos": [{"id": "new", "content": "new task"}]}))
        .await
        .expect("call succeeds");

    assert!(result.is_success());
    assert_eq!(result.data["oldTodos"][0]["content"], "old task");
    assert_eq!(result.data["newTodos"][0]["content"], "new task");
    assert_eq!(result.data["merge"], false);
    assert_eq!(result.render_hint.unwrap().metadata["count"], 1);
}

#[tokio::test]
async fn write_tool_execute_writes_todos() {
    let session = session("write-execute");
    let result = TodoWriteTool::new(session.clone())
        .execute(json!({"todos": [{"id": 9, "content": "execute task"}]}))
        .await
        .expect("execute succeeds");

    assert!(result.success);
    assert_eq!(serde_json::from_str::<Value>(&result.output).unwrap()[0]["id"], "9");
    assert_eq!(read_session_todos(&session)[0].content, "execute task");
}
