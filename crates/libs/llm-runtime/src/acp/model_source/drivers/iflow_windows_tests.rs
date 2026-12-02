use super::verify_windows_history;
use std::{fs, path::PathBuf};

#[test]
fn windows_iflow_history_keeps_each_session_in_its_own_private_directory() {
    let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let fixture = tempfile::tempdir_in(parent).unwrap();
    let root = fixture.path().join("shiju-acp-iflow-history");
    let first = root.join("a".repeat(64));
    let second = root.join("b".repeat(64));

    verify_windows_history(&root, &first).unwrap();
    fs::write(first.join("session.json"), b"fixture history").unwrap();
    verify_windows_history(&root, &second).unwrap();
    verify_windows_history(&root, &first).unwrap();
    assert_eq!(fs::read(first.join("session.json")).unwrap(), b"fixture history");
    assert_eq!(fs::read_dir(second).unwrap().count(), 0);
}

#[test]
fn windows_iflow_history_rejects_existing_inherited_dacls() {
    let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let fixture = tempfile::tempdir_in(parent).unwrap();
    let root = fixture.path().join("shiju-acp-iflow-history");
    let history = root.join("a".repeat(64));

    fs::create_dir(&root).unwrap();
    assert!(verify_windows_history(&root, &history).is_err());
    assert!(!history.exists());
    fs::remove_dir(&root).unwrap();

    super::super::super::windows_private_dir::create_or_verify(&root).unwrap();
    fs::create_dir(&history).unwrap();
    fs::write(history.join("session.json"), b"untouched").unwrap();
    assert!(verify_windows_history(&root, &history).is_err());
    assert_eq!(fs::read(history.join("session.json")).unwrap(), b"untouched");
}
