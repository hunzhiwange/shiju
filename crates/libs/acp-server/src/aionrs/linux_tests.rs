use super::{Lease, map_path, relay_address};
use serde_json::json;
use std::{fs, path::Path};

#[test]
fn acp_linux_aionrs_snapshot_is_private_and_excludes_local_configuration() {
    let source = tempfile::tempdir().unwrap();
    fs::write(source.path().join("file.txt"), "original").unwrap();
    fs::write(source.path().join(".env"), "private").unwrap();
    fs::write(source.path().join(".aionrs.toml"), "private").unwrap();
    fs::create_dir(source.path().join(".git")).unwrap();
    fs::write(source.path().join(".git/config"), "private").unwrap();
    let lease = Lease::snapshot(source.path()).unwrap();
    fs::write(source.path().join("file.txt"), "changed").unwrap();
    assert_eq!(fs::read_to_string(lease.workspace.join("file.txt")).unwrap(), "original");
    assert!(!lease.workspace.join(".env").exists());
    assert!(!lease.workspace.join(".git").exists());
    assert!(!lease.workspace.join(".aionrs.toml").exists());
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        fs::metadata(lease.workspace.parent().unwrap()).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(fs::metadata(&lease.workspace).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(
        fs::metadata(lease.workspace.join("file.txt")).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn acp_linux_aionrs_snapshot_rejects_links_and_special_files() {
    let source = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret"), "private").unwrap();
    std::os::unix::fs::symlink(outside.path(), source.path().join("outside")).unwrap();
    assert!(Lease::snapshot(source.path()).is_err());
    fs::remove_file(source.path().join("outside")).unwrap();
    fs::hard_link(outside.path().join("secret"), source.path().join("hardlink")).unwrap();
    assert!(Lease::snapshot(source.path()).is_err());
    fs::remove_file(source.path().join("hardlink")).unwrap();
    let socket = std::os::unix::net::UnixListener::bind(source.path().join("socket")).unwrap();
    assert!(Lease::snapshot(source.path()).is_err());
    drop(socket);
    fs::remove_file(source.path().join("socket")).unwrap();
    let alias = source.path().join("alias");
    std::os::unix::fs::symlink(outside.path(), &alias).unwrap();
    fs::create_dir(outside.path().join("nested")).unwrap();
    assert!(Lease::snapshot(&alias.join("nested")).is_err());
}

#[test]
fn acp_linux_aionrs_tool_paths_use_the_read_only_snapshot() {
    let source = tempfile::tempdir().unwrap();
    fs::write(source.path().join("file.txt"), "content").unwrap();
    let lease = Lease::snapshot(source.path()).unwrap();
    assert!(lease.workspace_tool("Read", &json!({"file_path":"/tmp/work/file.txt"})));
    assert!(lease.workspace_tool("Read", &json!({"file_path":"file.txt"})));
    assert!(!lease.workspace_tool("Read", &json!({"file_path":"/etc/passwd"})));
    assert!(!lease.workspace_tool("Read", &json!({"file_path":"../outside"})));
    assert!(!lease.workspace_tool("Write", &json!({"file_path":"file.txt"})));
    assert!(!lease.workspace_tool("Edit", &json!({"file_path":"file.txt"})));
    assert!(
        map_path(Path::new("/tmp/work/../outside"), Path::new("/tmp/work"), &lease.workspace)
            .is_none()
    );
}

#[test]
fn acp_linux_aionrs_relay_accepts_only_the_bound_ipv4_origin() {
    assert_eq!(relay_address("http://127.0.0.1:8041/v1").unwrap().port(), 8041);
    for endpoint in [
        "http://127.0.0.1:0/v1",
        "https://127.0.0.1:8041/v1",
        "http://localhost:8041/v1",
        "http://user@127.0.0.1:8041/v1",
        "http://127.0.0.1:8041/v1?token=redacted",
        "http://[::1]:8041/v1",
    ] {
        assert!(relay_address(endpoint).is_err());
    }
}
