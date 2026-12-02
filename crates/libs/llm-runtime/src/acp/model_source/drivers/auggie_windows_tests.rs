use super::prepare_history_directory;
use std::{fs, path::PathBuf};

fn fixture() -> tempfile::TempDir {
    let local_app_data = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    tempfile::tempdir_in(local_app_data).unwrap()
}

#[test]
fn windows_auggie_history_reuses_only_the_matching_session_directory() {
    let root = fixture();
    let first = format!("vw-session-model:{}", "a".repeat(64));
    let second = format!("vw-session-model:{}", "b".repeat(64));

    let history = prepare_history_directory(root.path(), Some(&first)).unwrap();
    fs::write(history.join("marker"), b"existing history").unwrap();
    assert_eq!(prepare_history_directory(root.path(), Some(&first)).unwrap(), history);
    assert_eq!(fs::read(history.join("marker")).unwrap(), b"existing history");
    let other = prepare_history_directory(root.path(), Some(&second)).unwrap();
    assert_ne!(history, other);
    assert_eq!(fs::read_dir(other).unwrap().count(), 0);
}

#[test]
fn windows_auggie_history_rejects_invalid_references_before_creating_state() {
    let root = fixture();
    let invalid = format!("vw-session-model:../{}", "a".repeat(61));
    for reference in [None, Some("short"), Some(invalid.as_str())] {
        assert!(prepare_history_directory(root.path(), reference).is_err());
    }
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
}

#[test]
fn windows_auggie_history_rejects_an_inherited_dacl_without_repairing_it() {
    let root = fixture();
    let state = root.path().join("shiju-acp-auggie-history");
    let reference = "a".repeat(64);
    let launch_reference = format!("vw-session-model:{reference}");
    let history = state.join(reference);

    fs::create_dir(&state).unwrap();
    assert!(prepare_history_directory(root.path(), Some(&launch_reference)).is_err());
    assert!(!history.exists());
    fs::remove_dir(&state).unwrap();

    super::super::super::windows_private_dir::create_or_verify(&state).unwrap();
    fs::create_dir(&history).unwrap();
    fs::write(history.join("marker"), b"unchanged").unwrap();
    assert!(prepare_history_directory(root.path(), Some(&launch_reference)).is_err());
    assert_eq!(fs::read(history.join("marker")).unwrap(), b"unchanged");
    assert!(prepare_history_directory(root.path(), Some(&launch_reference)).is_err());
}
