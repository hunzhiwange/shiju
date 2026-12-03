use super::linux::{claim_stage, verify_staged_config};
use super::{AcpClient, AcpError, AuggieSandbox, PermissionMode};
use crate::types::AcpAgentConfig;
use std::collections::HashMap;
use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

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

fn client(
    launch: &std::sync::Arc<tempfile::TempDir>,
    relay_socket: PathBuf,
    args: Vec<String>,
) -> AcpClient {
    let workspace = launch.path().canonicalize().unwrap();
    let workspace = workspace.as_path();
    AcpClient::new(
        "auggie",
        AcpAgentConfig {
            command: workspace.join("linux/node").to_string_lossy().into(),
            args,
            env: HashMap::from([("VW_ACP_LAUNCH_REFERENCE".into(), "fixture-reference".into())]),
        },
    )
    .with_desktop_workspace(Some(workspace.into()))
    .with_permission_mode(PermissionMode::ApproveReads)
    .with_auggie_sandbox(Some(AuggieSandbox {
        workspace: workspace.into(),
        home: workspace.join("linux/state"),
        launch: workspace.into(),
        history: workspace.join("linux/state/history"),
        skill_roots: Vec::new(),
        relay_socket,
        launch_directory: std::sync::Arc::downgrade(launch),
    }))
}

#[test]
fn acp_linux_auggie_launch_rejects_unreviewed_runtime_and_custom_arguments() {
    let root = std::sync::Arc::new(tempfile::tempdir().unwrap());
    let socket = root.path().join("relay.sock");
    let extended = client(&root, socket.clone(), vec!["--acp".into(), "--allow-all".into()]);
    assert!(matches!(extended.launch_args(), Err(AcpError::Initialize(_))));
    let stage = root.path().join("linux");
    fs::create_dir(&stage).unwrap();
    fs::set_permissions(&stage, Permissions::from_mode(0o700)).unwrap();
    let node = stage.join("node");
    fs::write(&node, b"unregistered staged Node").unwrap();
    fs::set_permissions(&node, Permissions::from_mode(0o700)).unwrap();
    let candidate = client(&root, socket, vec!["--acp".into()]);
    assert!(matches!(
        candidate.spawn_child(),
        Err(AcpError::Initialize(reason))
            if reason.contains("Linux session runtime was not derived by this request host")
    ));
    assert_eq!(candidate.protocol_workspace(root.path()), Path::new("/tmp/work"));
}

#[test]
fn acp_linux_auggie_requires_an_explicit_unix_socket() {
    let root = std::sync::Arc::new(tempfile::tempdir().unwrap());
    for invalid in [PathBuf::new(), PathBuf::from("relay.sock")] {
        let candidate = client(&root, invalid, vec!["--acp".into()]);
        assert!(matches!(
            candidate.spawn_child(),
            Err(AcpError::Initialize(reason)) if reason.contains("private Unix relay socket")
        ));
    }
}

#[test]
fn acp_linux_auggie_borrows_the_owners_unix_listener() {
    let root = std::sync::Arc::new(tempfile::tempdir().unwrap());
    let socket = root.path().join("relay.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let candidate = client(&root, socket.clone(), vec!["--acp".into()]);
    let sandbox = candidate.auggie_sandbox.as_ref().unwrap();
    assert_eq!(sandbox.required_relay_socket().unwrap(), socket);
    drop(candidate);
    let _connection = UnixStream::connect(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_ok());
}

#[test]
fn acp_linux_auggie_sandbox_refuses_to_spawn_after_its_launch_owner_is_gone() {
    let launch = std::sync::Arc::new(tempfile::tempdir().unwrap());
    let socket = launch.path().join("relay.sock");
    let candidate = client(&launch, socket, vec!["--acp".into()]);
    drop(launch);
    let sandbox = candidate.auggie_sandbox.as_ref().unwrap();
    assert!(matches!(
        sandbox.linux_command("/unused", "fixture-reference"),
        Err(AcpError::Initialize(reason)) if reason.contains("directory owner is gone")
    ));
}
