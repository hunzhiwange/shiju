use super::history::*;

#[test]
fn collab_17_cursor_preserves_ties_and_rejects_invalid_keys() {
    let cursor = parse_cursor("42:a:b/1").unwrap();
    assert_eq!(cursor.created_at_ms, 42);
    assert_eq!(cursor.run_id, "a:b/1");
    for bad in ["", "-1:x", "1: ", "9223372036854775808:x"] {
        assert!(parse_cursor(bad).is_err());
    }
}

#[test]
fn collab_17_terminal_and_archived_runs_are_read_only() {
    for status in
        [Status::Succeeded, Status::Failed, Status::Blocked, Status::Cancelled, Status::Interrupted]
    {
        assert!(!active(status));
    }
    assert!(active(Status::Accepted));
    assert!(active(Status::Running));
    assert!(!can_stop(Status::Running, true, Some(false)));
    assert!(!can_stop(Status::Running, false, Some(true)));
    assert!(!can_stop(Status::Running, false, None));
    assert!(can_stop(Status::Running, false, Some(false)));
}
