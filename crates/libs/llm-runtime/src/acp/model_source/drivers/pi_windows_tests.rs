use super::{private_directory, publish};
use serde_json::json;
use std::{fs, path::PathBuf};

#[test]
fn windows_pi_state_reopens_private_history_and_rejects_inherited_directories() {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let fixture = tempfile::tempdir_in(local).unwrap();
    let root = fixture.path().join("acp-pi-session-model");
    private_directory(&root).unwrap();

    let valid = root.join("valid-session");
    private_directory(&valid).unwrap();
    fs::write(valid.join("history.json"), b"existing history").unwrap();
    private_directory(&valid).unwrap();
    assert_eq!(fs::read(valid.join("history.json")).unwrap(), b"existing history");

    let invalid = root.join("inherited-session");
    fs::create_dir(&invalid).unwrap();
    assert!(private_directory(&invalid).is_err());
}

#[test]
fn windows_pi_config_publishes_once_in_verified_private_directory() {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let fixture = tempfile::tempdir_in(local).unwrap();
    let native = fixture.path().join("native");
    fs::create_dir(&native).unwrap();
    let first = json!({"defaultModel": "fixture"});
    assert!(publish(&native, "settings.json", &first).is_err());
    assert!(!native.join("settings.json").exists());

    fs::remove_dir(&native).unwrap();
    private_directory(&native).unwrap();
    publish(&native, "settings.json", &first).unwrap();
    assert!(publish(&native, "settings.json", &json!({"defaultModel": "other"})).is_err());
    assert!(publish(&native, "settings.json:stream", &first).is_err());
    let actual: serde_json::Value =
        serde_json::from_slice(&fs::read(native.join("settings.json")).unwrap()).unwrap();
    assert_eq!(actual, first);
    assert_eq!(fs::read_dir(&native).unwrap().count(), 1);
}
