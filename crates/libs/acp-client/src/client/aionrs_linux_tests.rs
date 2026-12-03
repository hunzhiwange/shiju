use super::*;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

struct Fixture {
    _root: tempfile::TempDir,
    workspace: PathBuf,
    command: PathBuf,
    env: HashMap<String, String>,
}

fn fixture() -> Fixture {
    let root = tempfile::Builder::new().prefix("shiju-acp-launch-").tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    for path in [base.join("linux"), base.join("state"), base.join("skills")] {
        fs::create_dir(&path).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let workspace =
        base.with_file_name(format!("{}-workspace", base.file_name().unwrap().to_string_lossy()));
    fs::create_dir(&workspace).unwrap();
    let command = base.join("linux/aionrs-acp");
    fs::write(&command, b"unreviewed bridge").unwrap();
    let env = HashMap::from([
        ("VW_ACP_LAUNCH_REFERENCE".into(), format!("vw-session-model:{}", "a".repeat(64))),
        ("SHIJU_AIONRS_SANDBOX".into(), "linux-restricted-stdio-v1".into()),
        ("SHIJU_AIONRS_STATE".into(), base.join("state").to_string_lossy().into()),
        ("SHIJU_AIONRS_SKILL_ROOT".into(), base.join("skills").to_string_lossy().into()),
        ("SHIJU_AIONRS_MCP".into(), base.join("state/m").to_string_lossy().into()),
        ("SHIJU_AIONRS_WORKSPACE".into(), workspace.to_string_lossy().into()),
        ("SHIJU_AIONRS_WRITE_ROOT".into(), workspace.to_string_lossy().into()),
        ("SHIJU_AIONRS_MCP_TOKEN".into(), "b".repeat(64)),
        ("API_KEY".into(), "c".repeat(64)),
        ("BASE_URL".into(), "http://127.0.0.1:12345/v1".into()),
        ("MODEL".into(), "fixture-model".into()),
        ("PROVIDER".into(), "openai".into()),
    ]);
    Fixture { _root: root, workspace, command, env }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.workspace);
    }
}

#[test]
fn aionrs_linux_binding_rejects_injected_environment_and_other_session_paths() {
    let f = fixture();
    assert!(binding_paths(&f.command, &f.env, &f.workspace).is_ok());
    for (key, value) in [
        ("LD_PRELOAD", "/tmp/injected.so"),
        ("HOME", "/tmp/other"),
        ("SHIJU_AIONRS_MCP", "/tmp/other.sock"),
        ("SHIJU_AIONRS_STATE", "/tmp/other-state"),
        ("SHIJU_AIONRS_SKILL_ROOT", "/tmp/other-skills"),
        ("SHIJU_AIONRS_WRITE_ROOT", "/tmp"),
        ("BASE_URL", "http://example.com:12345/v1"),
        ("BASE_URL", "http://127.0.0.1:12345/v1?token=secret"),
        ("API_KEY", "not-a-private-relay-token"),
        ("SHIJU_AIONRS_SANDBOX", "unrestricted"),
        ("VW_ACP_LAUNCH_REFERENCE", "forged"),
    ] {
        let mut env = f.env.clone();
        env.insert(key.into(), value.into());
        assert!(binding_paths(&f.command, &env, &f.workspace).is_err(), "accepted {key}");
    }
    assert!(binding_paths(&f.command, &f.env, f.command.parent().unwrap()).is_err());
}

#[test]
fn aionrs_linux_directory_rejects_public_permissions_and_symlinks() {
    let f = fixture();
    let state = f.command.parent().unwrap().parent().unwrap().join("state");
    assert!(private_directory(&state).is_ok());
    fs::set_permissions(&state, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(private_directory(&state).is_err());
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    let alias = state.with_file_name("alias");
    symlink(&state, &alias).unwrap();
    assert!(private_directory(&alias).is_err());
}

#[test]
fn aionrs_linux_structurally_valid_forgery_still_requires_an_active_reviewed_lease() {
    let f = fixture();
    let client = AcpClient::new(
        "aionrs",
        crate::types::AcpAgentConfig {
            command: f.command.to_string_lossy().into(),
            args: vec![],
            env: f.env.clone(),
        },
    )
    .with_desktop_workspace(Some(f.workspace.clone()))
    .with_permission_mode(PermissionMode::ApproveReads);
    assert!(spawn(&client, Some(&f.workspace)).is_err());
}
