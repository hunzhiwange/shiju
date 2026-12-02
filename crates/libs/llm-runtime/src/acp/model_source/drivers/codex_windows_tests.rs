use super::ensure_windows_private_history;
use std::{fs, path::PathBuf};

fn private_fixture_parent() -> tempfile::TempDir {
    let local_app_data = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    tempfile::tempdir_in(local_app_data).unwrap()
}

#[test]
fn windows_codex_history_reuses_session_state_and_rejects_an_inherited_acl() {
    let parent = private_fixture_parent();
    let root = parent.path().join("history");
    let session = root.join("会话");
    ensure_windows_private_history(&session).unwrap();
    let marker = session.join("marker");
    fs::write(&marker, b"saved").unwrap();
    ensure_windows_private_history(&session).unwrap();
    assert_eq!(fs::read(marker).unwrap(), b"saved");

    let inherited = root.join("inherited");
    fs::create_dir(&inherited).unwrap();
    assert!(ensure_windows_private_history(&inherited).is_err());
}

#[test]
fn windows_codex_history_rejects_an_inherited_root_before_creating_session_state() {
    let parent = private_fixture_parent();
    let root = parent.path().join("history");
    fs::create_dir(&root).unwrap();
    let session = root.join("session");
    assert!(ensure_windows_private_history(&session).is_err());
    assert!(!session.exists());
}
