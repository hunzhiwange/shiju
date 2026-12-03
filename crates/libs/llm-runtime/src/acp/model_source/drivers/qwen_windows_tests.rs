use super::{administrator_settings_path, prepare_runtime_directory, windows_history_directory};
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

fn profile(root: &Path, tenant: &str, generation: u64) -> super::AcpLaunchProfile {
    let mut profile = super::AcpLaunchProfile::new_for_agent(
        "qwen",
        &agent_config::schema::AcpAgentConfig {
            command: r"C:\reviewed\qwen-code\node\node.exe".into(),
            args: vec![
                r"C:\reviewed\qwen-code\lib\cli-entry.js".into(),
                "--acp".into(),
                "--experimental-skills".into(),
            ],
            ..Default::default()
        },
        model_transport::RelayIdentity {
            tenant: Default::default(),
            project: tenant.into(),
            session: "session".into(),
            provider: "fixture".into(),
            model: "qwen3-coder-plus".into(),
            generation,
        },
    )
    .unwrap();
    profile.bind_state_root("qwen", root.to_path_buf()).unwrap();
    profile
}

#[test]
fn windows_qwen_history_survives_rotation_and_separates_projects() {
    let root = private_root();
    let first = windows_history_directory(&profile(root.path(), "project-a", 0)).unwrap();
    fs::write(first.join("history.json"), b"fixture").unwrap();
    let rotated = windows_history_directory(&profile(root.path(), "project-a", 1)).unwrap();
    let other = windows_history_directory(&profile(root.path(), "project-b", 0)).unwrap();
    assert_eq!(first, rotated);
    assert_ne!(first, other);
    assert_eq!(fs::read(rotated.join("history.json")).unwrap(), b"fixture");
}

#[test]
fn windows_qwen_private_configuration_binds_main_and_auxiliary_model() {
    // Exercise private configuration after the separate installation gate.
    let root = private_root();
    let mut launch = profile(root.path(), "project", 0);
    super::configure_private(&mut launch, "http://127.0.0.1:12345").unwrap();
    let env = &launch.config().env;
    let settings = fs::read(&env["QWEN_CODE_SYSTEM_SETTINGS_PATH"]).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&settings).unwrap();
    assert_eq!(env["OPENAI_BASE_URL"], "http://127.0.0.1:12345/v1");
    assert_eq!(env["OPENAI_API_KEY"], launch.binding.bearer_token());
    assert_eq!(env["SHIJU_QWEN_MODEL_LOCK"], "qwen3-coder-plus");
    assert_eq!(
        value["modelProviders"]["openai"][0]["generationConfig"]["extra_body"]["model"],
        "qwen3-coder-plus"
    );
    let generation: serde_json::Value =
        serde_json::from_str(&env["SHIJU_QWEN_GENERATION_CONFIG"]).unwrap();
    assert_eq!(generation["extra_body"]["model"], "qwen3-coder-plus");
    assert_eq!(env[acp_client::CONNECTION_RELAY_ENV], "1");
    assert!(!String::from_utf8(settings).unwrap().contains(launch.binding.bearer_token()));
    let home = PathBuf::from(&env["QWEN_HOME"]);
    let history = PathBuf::from(&env["QWEN_RUNTIME_DIR"]);
    let binding = launch.binding.clone();
    let token = binding.bearer_token().to_owned();
    assert_eq!(
        &launch.config().args[..3],
        &[r"C:\reviewed\qwen-code\lib\cli-entry.js", "--acp", "--experimental-skills"]
    );
    drop(launch);
    assert!(!home.exists());
    assert!(history.is_dir());
    assert!(!binding.accepts(&token, binding.identity()));
}
