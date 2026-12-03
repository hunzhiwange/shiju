use super::{administrator_settings_path, prepare_runtime_directory};
use crate::acp::model_source::windows_private_dir;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn private_root() -> windows_private_dir::PrivateTempDir {
    let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    windows_private_dir::secure_new_temporary_directory(&parent, "qwen-history-test-").unwrap()
}

#[test]
fn windows_qwen_history_reuses_private_state_without_removing_history() {
    let root = private_root();
    let runtime = root.path().join("shiju-acp-qwen-history").join("session-generation");
    prepare_runtime_directory(&runtime).unwrap();
    let history = runtime.join("history.json");
    fs::write(&history, b"fixture history").unwrap();
    prepare_runtime_directory(&runtime).unwrap();
    assert_eq!(fs::read(history).unwrap(), b"fixture history");
}

#[test]
fn windows_qwen_history_rejects_inherited_acl_without_creating_session() {
    let root = private_root();
    let history = root.path().join("inherited");
    fs::create_dir(&history).unwrap();
    let runtime = history.join("session-generation");
    assert!(prepare_runtime_directory(&runtime).is_err());
    assert!(!runtime.exists());
}

#[test]
fn windows_qwen_history_rejects_files_and_relative_paths() {
    let root = private_root();
    let history = root.path().join("history-file");
    fs::write(&history, b"keep").unwrap();
    assert!(prepare_runtime_directory(&history.join("session-generation")).is_err());
    assert_eq!(fs::read(history).unwrap(), b"keep");
    assert!(prepare_runtime_directory(Path::new("relative/session")).is_err());
}

#[test]
fn windows_qwen_administrator_settings_follow_the_pinned_supplier_path() {
    let settings = administrator_settings_path();
    assert_eq!(settings, Path::new(r"C:\ProgramData\qwen-code\settings.json"));
    assert_eq!(
        settings.with_file_name("system-defaults.json"),
        Path::new(r"C:\ProgramData\qwen-code\system-defaults.json")
    );
}
