use super::linux::{claim_stage, verify_staged_config};
use super::{AcpClient, AcpError, AuggieSandbox, PermissionMode};
use crate::types::AcpAgentConfig;
use std::collections::HashMap;
use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

#[test]
fn acp_linux_auggie_stage_can_only_be_held_by_one_process_owner() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    fs::set_permissions(&root, Permissions::from_mode(0o700)).unwrap();
    let lease = claim_stage(&root).unwrap();
    assert_eq!(claim_stage(&root).unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
    drop(lease);
    assert!(claim_stage(&root).is_ok());
    fs::set_permissions(&root, Permissions::from_mode(0o755)).unwrap();
    assert!(claim_stage(&root).is_err());
}

#[test]
fn acp_linux_auggie_config_permits_only_two_private_regular_files() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path();
    let model = config.join("model.json");
    let session = config.join("session.json");
    let write_private = |path: &Path| {
        fs::write(path, "{}").unwrap();
        fs::set_permissions(path, Permissions::from_mode(0o600)).unwrap();
    };
    write_private(&model);
    assert!(verify_staged_config(config).is_err());
    symlink(&model, &session).unwrap();
    assert!(verify_staged_config(config).is_err());
    fs::remove_file(&session).unwrap();
    write_private(&session);
    assert!(verify_staged_config(config).is_ok());
    write_private(&config.join("other.json"));
    assert!(verify_staged_config(config).is_err());
}

#[test]
fn acp_linux_auggie_launch_rejects_unreviewed_runtime_and_custom_arguments() {
    let root = tempfile::tempdir().unwrap();
    let make_client = |args| {
        let workspace = root.path().to_path_buf();
        AcpClient::new(
            "auggie",
            AcpAgentConfig {
                command: workspace.join("node").to_string_lossy().into(),
                args,
                env: HashMap::from([(
                    "VW_ACP_LAUNCH_REFERENCE".into(),
                    "fixture-reference".into(),
                )]),
            },
        )
        .with_desktop_workspace(Some(workspace.clone()))
        .with_permission_mode(PermissionMode::ApproveReads)
        .with_auggie_sandbox(Some(AuggieSandbox {
            workspace: workspace.clone(),
            home: workspace.join("linux/state"),
            launch: workspace.clone(),
            history: workspace.join("linux/state/history"),
            skill_roots: Vec::new(),
            relay_port: 1,
        }))
    };
    let extended = make_client(vec!["--acp".into(), "--allow-all".into()]);
    assert!(matches!(extended.launch_args(), Err(AcpError::Initialize(_))));
    let candidate = make_client(vec!["--acp".into()]);
    assert!(matches!(candidate.spawn_child(), Err(AcpError::Initialize(_))));
    assert_eq!(candidate.protocol_workspace(root.path()), Path::new("/tmp/work"));
}
