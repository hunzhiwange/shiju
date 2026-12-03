use super::{conflicting_environment, private_directory, publish, windows_private_environment};
use serde_json::json;
use std::{fs, path::PathBuf};

#[test]
fn windows_pi_binds_node_adapter_and_engine_under_one_runtime_root() {
    let root = PathBuf::from(r"C:\private\Pi 安装");
    let node = root.join("node.exe");
    let script = root.join("node_modules/pi-acp/dist/index.js").to_str().unwrap().to_owned();
    let args = vec![script.clone()];
    assert_eq!(
        super::windows_entry_paths(node.to_str().unwrap(), &args).unwrap(),
        root.join("engine/node_modules/@mariozechner/pi-coding-agent/dist/cli.js")
    );
    for invalid in [
        vec![],
        vec!["pi-acp".into()],
        vec![script.clone(), "--help".into()],
        vec!["--eval".into(), script.clone()],
        vec![r"C:\other\index.js".into()],
    ] {
        assert!(super::windows_entry_paths(node.to_str().unwrap(), &invalid).is_err());
    }
    for command in ["node", "node.exe", r"C:\private\npm.cmd", r"C:\private\pi.exe"] {
        assert!(super::windows_entry_paths(command, &args).is_err());
    }
}

#[test]
fn windows_pi_rejects_case_aliases_of_supplier_lookup_paths() {
    for key in [
        "HOME",
        "USERPROFILE",
        "PATH",
        "NODE_PATH",
        "NODE_OPTIONS",
        "BUN_OPTIONS",
        "PI_ACP_STATE_DIR",
        "VW_PI_RELAY_TOKEN",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_CONFIG_HOME",
        "XDG_CONFIG_DIRS",
        "XDG_DATA_HOME",
        "XDG_DATA_DIRS",
        "XDG_STATE_HOME",
        "XDG_CACHE_HOME",
        "XDG_RUNTIME_DIR",
        "TEMP",
        "TMP",
    ] {
        assert!(conflicting_environment(key), "{key}");
        assert!(conflicting_environment(&key.to_ascii_lowercase()), "{key}");
    }
    assert!(!conflicting_environment("SHIJU_PI_SKILL_ROOT"));
    assert!(!conflicting_environment("SYSTEMROOT"));
}

#[test]
fn windows_pi_lookup_paths_are_private_reusable_and_do_not_contain_credentials() {
    use config_runtime_paths::windows_private_dir::{DirectoryGuard, PrivateTempDir};

    let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let root = PrivateTempDir::new_in(&parent, "shiju-pi-windows-test-").unwrap();
    let native = root.path().join("私有配置");
    private_directory(&native).unwrap();
    let environment = windows_private_environment(&native).unwrap();
    assert_eq!(environment.len(), 11);
    for path in environment.values() {
        let path = PathBuf::from(path);
        assert!(path.is_absolute() && path.starts_with(&native));
        let _guard = DirectoryGuard::open(&path).unwrap();
        private_directory(&path).unwrap();
    }
    fs::write(native.join("state/history"), b"history").unwrap();
    assert_eq!(windows_private_environment(&native).unwrap(), environment);
    assert_eq!(fs::read(native.join("state/history")).unwrap(), b"history");
    assert!(!environment.contains_key("VW_PI_RELAY_TOKEN"));
    assert!(!environment.contains_key("HOME"));
    assert!(!environment.contains_key("USERPROFILE"));
}

#[test]
fn windows_pi_lookup_paths_reject_inherited_child_without_repairing_permissions() {
    use config_runtime_paths::windows_private_dir::PrivateTempDir;

    let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let root = PrivateTempDir::new_in(&parent, "shiju-pi-windows-test-").unwrap();
    let native = root.path().join("native");
    private_directory(&native).unwrap();
    fs::create_dir(native.join("config")).unwrap();
    assert!(windows_private_environment(&native).is_err());
    assert!(private_directory(&native.join("config")).is_err());
    assert_eq!(fs::read_dir(&native).unwrap().count(), 1);
    assert!(windows_private_environment(std::path::Path::new("relative")).is_err());
}

#[test]
fn windows_pi_private_lookup_paths_do_not_enable_unreviewed_model_sources() {
    assert_eq!(acp_agent_registry::windows_acp_model_sources("pi"), (false, false));
}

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
