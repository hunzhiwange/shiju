use super::*;

fn hit(line_number: usize, line: &str, start: usize, end: usize) -> DirectoryTextMatch {
    DirectoryTextMatch { path: "a.txt".into(), line_number, line: line.into(), start, end }
}

#[test]
fn replaces_only_reviewed_ranges_and_preserves_line_endings() {
    let matches = [hit(1, "前a a", 3, 4), hit(1, "前a a", 5, 6), hit(3, "a", 0, 1)];
    let source = "前a a\r\na\na";
    assert_eq!(replace_matches(source, &matches, "新").unwrap(), "前新 新\r\na\n新");
    assert_eq!(replace_matches(source, &matches, "").unwrap(), "前 \r\na\n");
    assert_eq!(replace_matches("a\n", &[hit(1, "a", 1, 1)], "$1").unwrap(), "a$1\n");
}

#[test]
fn rejects_stale_missing_overlapping_or_invalid_ranges() {
    for matches in [
        vec![hit(1, "old", 0, 1)],
        vec![hit(2, "中文", 0, 3)],
        vec![hit(1, "中文", 0, 6), hit(1, "中文", 3, 6)],
        vec![hit(1, "中文", 0, 1)],
        vec![hit(1, "中文", 3, usize::MAX)],
    ] {
        assert!(replace_matches("中文", &matches, "x").is_none());
    }
}

#[tokio::test]
async fn groups_hits_into_one_checked_write_and_stops_at_a_stale_file() {
    use serde_json::json;
    let server = crate::test_support::server(vec![
        (200, json!({"root_directory":"/repo","path":"a.txt","content":"ab ab\r\n"})),
        (200, json!({"ok":true,"root_directory":"/repo","path":"a.txt","bytes_written":5})),
        (200, json!({"root_directory":"/repo","path":"b.txt","content":"changed"})),
    ]);
    let mut stale = hit(1, "ab", 0, 2);
    stale.path = "b.txt".into();
    let matches = vec![hit(1, "ab ab", 3, 5), stale, hit(1, "ab ab", 0, 2)];
    let error = server.client().replace_directory_matches("/repo", matches, "x").await.unwrap_err();
    assert_eq!(error.completed, 2);
    assert_eq!(error.path, "b.txt");
    assert!(error.gateway_error.is_none());
    assert_eq!(server.take_request().body["path"], "a.txt");
    let write = server.take_request();
    assert_eq!(write.method, "PATCH");
    assert_eq!(
        write.body,
        json!({
            "directory":"/repo","path":"a.txt","expected":"ab ab\r\n","content":"x x\r\n"
        })
    );
    assert_eq!(server.take_request().body["path"], "b.txt");
    server.join();
}
