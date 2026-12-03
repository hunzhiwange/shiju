use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

#[test]
fn sigit_linux_uses_the_isolated_workspace_and_disables_native_callbacks() {
    let workspace = Path::new("/host/private/project");
    let isolated = Path::new(acp_host_io::isolated_stdio::ISOLATED_UNIX_RELAY_WORKSPACE);
    let mut config = crate::types::AcpAgentConfig::default();
    let native = AcpClient::new("sigit", config.clone());
    assert_eq!(native.protocol_workspace(workspace), workspace);
    assert!(!native.sandboxed_native_io());
    config.env.insert("VW_ACP_LAUNCH_REFERENCE".into(), "vw-session-model:abcd".into());
    let readonly = AcpClient::new("sigit", config);
    assert_eq!(readonly.protocol_workspace(workspace), isolated);
    assert!(readonly.sandboxed_native_io());
}

#[test]
fn sigit_linux_relay_rejects_nonlocal_and_extra_routes() {
    assert_eq!(relay("http://127.0.0.1:12345/").unwrap().port(), 12345);
    for endpoint in [
        "https://127.0.0.1:1/",
        "http://localhost:1/",
        "http://127.0.0.1:0/",
        "http://127.0.0.1:1/v1",
        "http://127.0.0.1:1/?token=secret",
        "http://127.0.0.1:1@remote/",
    ] {
        assert!(relay(endpoint).is_err());
    }
}

#[test]
fn sigit_linux_config_requires_private_fixed_model_data() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("sigit.json");
    fs::write(
        &path,
        serde_json::to_vec(&serde_json::json!({"model":"fixture", "token":"a".repeat(64)}))
            .unwrap(),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(verify_config(root.path()).is_ok());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(verify_config(root.path()).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(root.path().join("extra"), b"config").unwrap();
    assert!(verify_config(root.path()).is_err());
    fs::remove_file(root.path().join("extra")).unwrap();
    fs::rename(&path, root.path().join("target")).unwrap();
    symlink(root.path().join("target"), &path).unwrap();
    assert!(verify_config(root.path()).is_err());
}

#[test]
fn sigit_linux_stage_lease_rejects_concurrent_launch_and_public_directory() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().canonicalize().unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    let lease = private_stage(&path).unwrap();
    assert!(private_stage(&path).is_err());
    drop(lease);
    assert!(private_stage(&path).is_ok());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(private_stage(&path).is_err());
}
