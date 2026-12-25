use super::preview;

#[test]
fn diagrams_accept_fence_metadata_and_both_palettes() {
    for source in [
        "flowchart TD\n A[开始] --> B[完成]",
        "mindmap\n  root\n    child",
        "sequenceDiagram\n Alice->>Bob: Hello",
    ] {
        for dark in [false, true] {
            assert!(preview::<()>(Some("Mermaid title"), source, dark).is_some());
        }
    }
}

#[test]
fn ordinary_invalid_and_oversized_code_keep_the_source_view() {
    assert!(preview::<()>(Some("rust"), "flowchart TD\n A --> B", false).is_none());
    assert!(preview::<()>(Some("mermaid"), "not-a-diagram", false).is_none());
    assert!(preview::<()>(Some("mermaid"), &"x".repeat(16385), false).is_none());
}
