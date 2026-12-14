use todo_types as todo;

fn item(id: &str, content: &str, status: &str) -> todo::Todo {
    todo::Todo {
        id: id.to_string(),
        content: content.to_string(),
        status: status.to_string(),
        priority: "medium".to_string(),
    }
}

#[test]
fn build_todo_status_patches_updates_all_or_only_first_needed_item() {
    let items = vec![
        item("1", "completed", "completed"),
        item("2", "active", "in_progress"),
        item("3", "waiting", "pending"),
    ];

    let all = super::build_todo_status_patches(&items, "completed", false);
    assert_eq!(all.len(), 2);
    assert_eq!(all[0], serde_json::json!({ "id": "2", "status": "completed" }));
    assert_eq!(all[1], serde_json::json!({ "id": "3", "status": "completed" }));

    let first = super::build_todo_status_patches(&items, "in_progress", true);
    assert!(first.is_empty());
}

#[test]
fn build_todo_status_patches_skips_completed_and_target_status_items() {
    let items = vec![
        item("1", "done", "completed"),
        item("2", "already", "pending"),
        item("3", "later", "in_progress"),
    ];

    let patches = super::build_todo_status_patches(&items, "pending", false);
    assert_eq!(patches, vec![serde_json::json!({ "id": "3", "status": "pending" })]);

    let only_first_stops_when_first_incomplete_already_has_target_status =
        super::build_todo_status_patches(&items, "pending", true);
    assert!(only_first_stops_when_first_incomplete_already_has_target_status.is_empty());

    let completed = vec![item("1", "done", "completed")];
    assert!(super::build_todo_status_patches(&completed, "completed", false).is_empty());
}

#[test]
fn build_todo_status_patches_returns_empty_for_empty_input() {
    assert!(super::build_todo_status_patches(&[], "completed", false).is_empty());
    assert!(super::build_todo_status_patches(&[], "in_progress", true).is_empty());
}

#[test]
fn build_todo_status_patches_only_updates_first_eligible_item() {
    let items = vec![
        item("1", "done", "completed"),
        item("2", "first", "pending"),
        item("3", "second", "pending"),
    ];

    let patches = super::build_todo_status_patches(&items, "in_progress", true);

    assert_eq!(patches, vec![serde_json::json!({ "id": "2", "status": "in_progress" })]);
}

#[test]
fn patches_only_first_incomplete_to_in_progress() {
    let items = vec![
        todo::Todo {
            content: "a".to_string(),
            status: "pending".to_string(),
            priority: "high".to_string(),
            id: "1".to_string(),
        },
        todo::Todo {
            content: "b".to_string(),
            status: "in_progress".to_string(),
            priority: "high".to_string(),
            id: "2".to_string(),
        },
        todo::Todo {
            content: "c".to_string(),
            status: "pending".to_string(),
            priority: "high".to_string(),
            id: "3".to_string(),
        },
    ];

    let patches = super::build_todo_status_patches(&items, "in_progress", true);

    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].get("id").and_then(|v| v.as_str()), Some("1"));
    assert_eq!(patches[0].get("status").and_then(|v| v.as_str()), Some("in_progress"));
}

#[test]
fn patches_all_incomplete_to_completed() {
    let items = vec![
        todo::Todo {
            content: "a".to_string(),
            status: "completed".to_string(),
            priority: "high".to_string(),
            id: "1".to_string(),
        },
        todo::Todo {
            content: "b".to_string(),
            status: "in_progress".to_string(),
            priority: "high".to_string(),
            id: "2".to_string(),
        },
        todo::Todo {
            content: "c".to_string(),
            status: "pending".to_string(),
            priority: "high".to_string(),
            id: "3".to_string(),
        },
    ];

    let patches = super::build_todo_status_patches(&items, "completed", false);

    assert_eq!(patches.len(), 2);
    assert_eq!(patches[0].get("id").and_then(|v| v.as_str()), Some("2"));
    assert_eq!(patches[1].get("id").and_then(|v| v.as_str()), Some("3"));
}
