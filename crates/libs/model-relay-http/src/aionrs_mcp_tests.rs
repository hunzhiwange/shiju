use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[tokio::test]
async fn acp_linux_aionrs_relay_observes_revocation_while_a_tool_is_running() {
    let allowed = Arc::new(AtomicBool::new(true));
    let check = allowed.clone();
    let socket = Socket {
        path: "/unused/private/socket".into(),
        token: "unused".into(),
        current: Some(Arc::new(move || check.load(Ordering::SeqCst))),
    };
    assert!(socket.accepts());
    allowed.store(false, Ordering::SeqCst);
    assert!(!socket.accepts());
    tokio::time::timeout(Duration::from_secs(1), wait_for_revocation(socket.current.clone()))
        .await
        .unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn acp_linux_aionrs_revoked_catalog_never_connects_to_the_private_broker() {
    let socket = Socket {
        path: "/unused/private/socket".into(),
        token: "unused".into(),
        current: Some(Arc::new(|| false)),
    };
    assert_eq!(
        exchange(&socket, json!({"catalog":true})).await.unwrap_err(),
        StatusCode::FORBIDDEN
    );
}

#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[tokio::test]
async fn acp_linux_aionrs_long_socket_exchange_preserves_auth_and_revocation() {
    use std::os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, PermissionsExt},
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let root = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let directory = root.path().canonicalize().unwrap().join("a".repeat(120));
    std::fs::DirBuilder::new().mode(0o700).create(&directory).unwrap();
    let parent = process_sandbox::bubblewrap::open_private_stdio_directory(&directory).unwrap();
    let short = std::path::PathBuf::from(format!("/proc/self/fd/{}/m", parent.as_raw_fd()));
    let listener = tokio::net::UnixListener::bind(&short).unwrap();
    std::fs::set_permissions(&short, std::fs::Permissions::from_mode(0o600)).unwrap();
    let allowed = Arc::new(AtomicBool::new(true));
    let check = allowed.clone();
    let channel = Socket {
        path: directory.join("m"),
        token: "private-fixture-token".into(),
        current: Some(Arc::new(move || check.load(Ordering::SeqCst))),
    };
    let peer = tokio::spawn(async move {
        for revoke in [false, true] {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            stream.read_to_end(&mut bytes).await.unwrap();
            let request: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(request["token"], "private-fixture-token");
            if revoke {
                allowed.store(false, Ordering::SeqCst);
            }
            stream.write_all(br#"{"catalog":[]}"#).await.unwrap();
        }
    });
    assert_eq!(exchange(&channel, json!({"catalog":true})).await.unwrap(), json!({"catalog":[]}));
    assert_eq!(
        exchange(&channel, json!({"catalog":true})).await.unwrap_err(),
        StatusCode::FORBIDDEN
    );
    peer.await.unwrap();
    drop(parent);
}

#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[tokio::test]
async fn acp_linux_aionrs_connector_rejects_links_regular_files_and_public_socket() {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt, symlink};
    let root = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let root = root.path().canonicalize().unwrap();
    let state = root.join("state");
    std::fs::DirBuilder::new().mode(0o700).create(&state).unwrap();
    let socket = state.join("m");
    std::fs::write(&socket, b"not a socket").unwrap();
    assert!(socket_linux::connect(&socket).await.is_err());
    std::fs::remove_file(&socket).unwrap();
    let _listener = tokio::net::UnixListener::bind(&socket).unwrap();
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o666)).unwrap();
    assert!(socket_linux::connect(&socket).await.is_err());
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).unwrap();
    symlink(&state, root.join("alias")).unwrap();
    assert!(socket_linux::connect(&root.join("alias/m")).await.is_err());
    std::fs::rename(&socket, state.join("real")).unwrap();
    symlink(state.join("real"), &socket).unwrap();
    assert!(socket_linux::connect(&socket).await.is_err());
}
