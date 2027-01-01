use super::store::{read_for_ui, recover_lock, write_todos};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

fn session(name: &str) -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    format!("store-test-{name}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

fn parse(output: &str) -> Vec<Value> {
    serde_json::from_str(output).unwrap()
}

#[test]
fn recover_lock_clears_poisoned_state() {
    let values = Arc::new(Mutex::new(vec!["before"]));
    let values_for_panic = Arc::clone(&values);

    let result = std::thread::spawn(move || {
        let _guard = values_for_panic.lock().unwrap();
        panic!("poison lock");
    })
    .join();
    assert!(result.is_err());
    assert!(values.is_poisoned());

    recover_lock(&values).push("after");

    assert!(!values.is_poisoned());
    assert_eq!(*values.lock().unwrap(), vec!["before", "after"]);
}

#[test]
fn read_empty_session_returns_empty_list() {
    let session = session("empty");
    assert!(read_for_ui(&session).is_empty());
    assert!(super::read_session_todos(&session).is_empty());
}

#[test]
fn write_todos_replaces_and_normalizes_items() {
    let session = session("replace");
    let output = write_todos(
        &session,
        json!({"todos": [{"id": "", "content": " task ", "status": "pending"}]}),
    )
    .expect("write succeeds");

    assert!(output.contains("\"content\": \"task\""));
    let todos = super::read_session_todos(&session);
    assert_eq!(todos[0].id, "1");
}

#[test]
fn write_todos_merge_updates_existing_item() {
    let session = session("merge");
    write_todos(&session, json!({"todos": [{"id": 1, "content": "task"}]})).expect("seed succeeds");
    write_todos(&session, json!({"merge": true, "todos": [{"id": 1, "status": "completed"}]}))
        .expect("merge succeeds");

    let todos = super::read_session_todos(&session);
    assert_eq!(todos[0].status, "completed");
}

#[test]
fn merge_updates_by_content_and_prepends_new_items() {
    let session = session("merge-content");
    write_todos(
        &session,
        json!({"todos": [
            {"id": "a", "content": "Alpha", "status": "pending", "priority": "low"},
            {"id": "b", "content": "Beta", "status": "pending", "priority": "medium"}
        ]}),
    )
    .unwrap();

    let output = write_todos(
        &session,
        json!({"merge": true, "todos": [
            {"content": "Alpha", "status": "completed"},
            {"id": "c", "content": "Gamma"}
        ]}),
    )
    .unwrap();
    let todos = parse(&output);

    assert_eq!(todos.len(), 3);
    assert_eq!(todos[0]["content"], "Gamma");
    assert_eq!(todos[1]["content"], "Alpha");
    assert_eq!(todos[1]["status"], "completed");
}

#[test]
fn merge_rejects_unknown_ids_without_applying_partial_progress() {
    let session = session("missing-target");
    write_todos(&session, json!({"todos": [{"id":"1", "content":"task"}]})).unwrap();
    let error = write_todos(
        &session,
        json!({"merge":true, "todos":[
            {"id":"1","status":"completed"}, {"id":"missing","status":"blocked"}
        ]}),
    )
    .unwrap_err();
    assert!(error.to_string().contains("TodoRead"));
    assert_eq!(read_for_ui(&session)[0].status, "pending");
}

#[test]
fn advancing_requires_one_active_step_after_applying_all_patches() {
    let session = session("one-active");
    write_todos(
        &session,
        json!({"todos":[
            {"id":1,"content":"build","status":"in_progress"}, {"id":2,"content":"publish"}
        ]}),
    )
    .unwrap();
    let conflict = json!({"merge":true,"todos":[{"id":2,"status":"in_progress"}]});
    assert!(write_todos(&session, conflict).is_err());
    assert_eq!(read_for_ui(&session)[1].status, "pending");

    write_todos(
        &session,
        json!({"merge":true,"todos":[
            {"id":2,"status":"in_progress"}, {"id":1,"status":"completed"}
        ]}),
    )
    .unwrap();
    let items = read_for_ui(&session);
    assert_eq!(items[0].status, "completed");
    assert_eq!(items[1].status, "in_progress");
}

#[test]
fn blocked_todos_can_resume_and_finish_without_losing_their_identity() {
    let session = session("resume");
    write_todos(&session, json!({"todos": [{"id":1,"content":"publish"}]})).unwrap();
    for status in ["blocked", "in_progress", "completed"] {
        let result =
            write_todos(&session, json!({"merge":true,"todos":[{"id":1,"status":status}]}))
                .unwrap();
        let todos = parse(&result);
        assert_eq!(todos.len(), 1);
        assert_eq!(todos[0]["status"], status);
        assert_eq!(todos[0]["id"], "1");
        assert_eq!(todos[0]["content"], "publish");
    }
    assert!(
        write_todos(&session, json!({"merge":true,"todos":[{"id":1,"status":"done"}]}),).is_err()
    );
    assert_eq!(read_for_ui(&session)[0].status, "completed");
}

#[test]
fn merge_by_id_trims_updated_content_and_priority() {
    let session = session("merge-id-fields");
    write_todos(
        &session,
        json!({"todos": [{
            "id": "1",
            "content": "Original",
            "status": "pending",
            "priority": "low"
        }]}),
    )
    .unwrap();

    let output = write_todos(
        &session,
        json!({"merge": true, "todos": [{
            "id": " 1 ",
            "content": " Updated ",
            "priority": " high "
        }]}),
    )
    .unwrap();
    let todos = parse(&output);

    assert_eq!(todos.len(), 1);
    assert_eq!(todos[0]["id"], "1");
    assert_eq!(todos[0]["content"], "Updated");
    assert_eq!(todos[0]["status"], "pending");
    assert_eq!(todos[0]["priority"], "high");
}

#[test]
fn malformed_arguments_return_errors() {
    let session = session("errors");
    assert!(write_todos(&session, json!({})).is_err());
    assert!(write_todos(&session, json!({"todos": [{"status": "pending"}]})).is_err());
    assert!(write_todos(&session, json!({"merge": true, "todos": [{"content": 1}]})).is_err());
}
