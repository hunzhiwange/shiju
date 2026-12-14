use super::*;
use tempfile::TempDir;
use tool_types::{CommittedFileDelta, FileDeltaScope};

fn change(root: &Path, name: &str, kind: ChangeKind, old: &str, new: &str) -> FileChange {
    FileChange {
        file_path: root.canonicalize().unwrap().join(name),
        move_path: None,
        display_path: name.into(),
        kind,
        old_content: old.into(),
        new_content: new.into(),
        additions: 0,
        deletions: 0,
        patch_hunks: vec![],
        read_state_before: None,
    }
}

async fn apply(root: &Path, changes: &[FileChange], success: bool) -> Vec<CommittedFileDelta> {
    let (tx, rx) = std::sync::mpsc::channel();
    let security = SecurityPolicy { workspace_dir: root.to_owned(), ..SecurityPolicy::default() };
    let result = FileDeltaScope::new(root, "patch", move |delta| tx.send(delta).unwrap())
        .scope(apply_changes(&security, changes, |_| {}))
        .await;
    assert_eq!(result.is_ok(), success, "{result:?}");
    rx.try_iter().collect()
}

#[tokio::test]
async fn patch_committed_delta_order_and_overwrite() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    std::fs::write(root.join("source"), "original").unwrap();
    let mut moved = change(root, "source", ChangeKind::Move, "original", "final");
    moved.move_path = Some(root.join("target"));
    let changes = [
        change(root, "target", ChangeKind::Add, "", "one"),
        change(root, "target", ChangeKind::Update, "one", "two"),
        moved,
        change(root, "target", ChangeKind::Delete, "final", ""),
    ];
    let deltas = apply(root, &changes, true).await;
    assert_eq!(deltas.len(), 4);
    assert!(deltas.windows(2).all(|pair| pair[0].sequence < pair[1].sequence));
    let records: Vec<_> = deltas.iter().map(|d| d.change.as_ref().unwrap()).collect();
    assert_eq!(records[0].before, FileState::Missing);
    assert_eq!(records[0].after, FileState::Text("one".into()));
    assert_eq!(records[1].before, records[0].after);
    assert_eq!(records[1].after, FileState::Text("two".into()));
    assert_eq!(records[2].before, FileState::Text("original".into()));
    assert_eq!(records[2].overwritten, Some(records[1].after.clone()));
    assert_eq!(records[2].after, FileState::Text("final".into()));
    assert_eq!(records[3].before, records[2].after);
    assert_eq!(records[3].after, FileState::Missing);
    assert!(!root.join("source").exists() && !root.join("target").exists());
}

#[tokio::test]
async fn patch_committed_delta_stale_prefix_retry_and_restore() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    std::fs::write(root.join("b"), "external").unwrap();
    let changes = [
        change(root, "a", ChangeKind::Add, "", "first"),
        change(root, "b", ChangeKind::Update, "stale", "second"),
        change(root, "c", ChangeKind::Add, "", "third"),
    ];
    let prefix = apply(root, &changes, false).await;
    assert_eq!(prefix.len(), 1);
    assert_eq!(prefix[0].change.as_ref().unwrap().new_path, Path::new("a"));
    assert_eq!(std::fs::read_to_string(root.join("b")).unwrap(), "external");
    assert!(!root.join("c").exists());
    assert!(apply(root, &changes, false).await.is_empty());

    let restore = change(root, "a", ChangeKind::Delete, "first", "");
    let reverted = apply(root, &[restore], true).await;
    assert_eq!(reverted.len(), 1);
    assert_eq!(reverted[0].change.as_ref().unwrap().after, FileState::Missing);
    assert!(!root.join("a").exists());
}

#[tokio::test]
async fn patch_committed_delta_unknown_overwrite_and_rejection() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    std::fs::write(root.join("binary"), [0xff]).unwrap();
    std::fs::create_dir(root.join("directory")).unwrap();
    let changes = [
        change(root, "binary", ChangeKind::Add, "", "text"),
        change(root, "directory", ChangeKind::Add, "", "rejected"),
    ];
    let deltas = apply(root, &changes, false).await;
    assert_eq!(deltas.len(), 1);
    assert!(deltas[0].change.is_none());
    assert_eq!(std::fs::read(root.join("binary")).unwrap(), b"text");
}

#[tokio::test]
async fn patch_committed_delta_failed_source_removal_keeps_destination_only() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let target = root.join("target");
    let mut moved = change(root, "source", ChangeKind::Move, "old", "new");
    moved.move_path = Some(target.clone());
    std::fs::write(&target, &moved.new_content).unwrap();
    // Source disappeared between the destination write and unlink.
    let (tx, rx) = std::sync::mpsc::channel();
    let result = FileDeltaScope::new(root, "move", move |delta| tx.send(delta).unwrap())
        .scope(finish_move(&moved, &target, FileState::Missing))
        .await;
    assert!(result.is_err());
    let record = rx.try_recv().unwrap().change.unwrap();
    assert_eq!(record.old_path, Path::new("target"));
    assert_eq!(record.new_path, record.old_path);
    assert_eq!(record.before, FileState::Missing);
    assert_eq!(record.after, FileState::Text("new".into()));
    assert!(record.overwritten.is_none());
    assert!(rx.try_recv().is_err());
}
