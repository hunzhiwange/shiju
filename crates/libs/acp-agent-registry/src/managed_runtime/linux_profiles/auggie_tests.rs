use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

fn fixture() -> (tempfile::TempDir, LinuxRuntimeContract) {
    let root = tempfile::tempdir().unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    fs::create_dir(root.path().join("package")).unwrap();
    fs::write(root.path().join("node"), b"node fixture").unwrap();
    fs::set_permissions(root.path().join("node"), fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(root.path().join("package/entry.mjs"), b"supplier fixture").unwrap();
    fs::set_permissions(root.path().join("package/entry.mjs"), fs::Permissions::from_mode(0o600))
        .unwrap();
    let files = [
        ("node", b"node fixture".as_slice(), true),
        ("package/entry.mjs", b"supplier fixture".as_slice(), false),
    ]
    .into_iter()
    .map(|(name, bytes, executable)| {
        (
            PathBuf::from(name),
            LinuxRuntimeFile { sha256: hex::encode(Sha256::digest(bytes)), executable },
        )
    })
    .collect();
    let contract = LinuxRuntimeContract {
        revision: "fixture".into(),
        version: "fixture".into(),
        target: format!("{}-unknown-linux-gnu", std::env::consts::ARCH),
        entry: "node".into(),
        args: vec!["--acp".into()],
        native: None,
        files,
    };
    (root, contract)
}

#[test]
fn acp_linux_auggie_payload_requires_complete_content_and_execution_modes() {
    let (root, contract) = fixture();
    verify_tree(root.path(), root.path(), &contract).unwrap();
    fs::write(root.path().join("package/entry.mjs"), "changed").unwrap();
    assert!(verify_tree(root.path(), root.path(), &contract).is_err());
    fs::write(root.path().join("package/entry.mjs"), b"supplier fixture").unwrap();
    fs::set_permissions(root.path().join("node"), fs::Permissions::from_mode(0o600)).unwrap();
    assert!(verify_tree(root.path(), root.path(), &contract).is_err());
}

#[test]
fn acp_linux_auggie_payload_rejects_additions_links_and_shared_inode_files() {
    let (root, contract) = fixture();
    let extra = root.path().join("package/injected.mjs");
    fs::write(&extra, "unreviewed").unwrap();
    assert!(verify_tree(root.path(), root.path(), &contract).is_err());
    fs::remove_file(extra).unwrap();
    let entry = root.path().join("package/entry.mjs");
    fs::remove_file(&entry).unwrap();
    symlink(root.path().join("node"), &entry).unwrap();
    assert!(verify_tree(root.path(), root.path(), &contract).is_err());
    fs::remove_file(&entry).unwrap();
    fs::hard_link(root.path().join("node"), &entry).unwrap();
    assert!(verify_tree(root.path(), root.path(), &contract).is_err());
}

#[test]
fn acp_linux_auggie_pinned_contract_covers_every_executable_boundary() {
    let Some(contract) = runtime().unwrap() else {
        assert!(!supports_target());
        return;
    };
    for name in [
        "node",
        "auggie",
        "package/node",
        "package/augment.mjs",
        "package/session-model.mjs",
        "package/linux-launch.mjs",
        "package/linux-http.mjs",
        "package/linux-mcp.mjs",
        "package/native/exec-lock.node",
        "libraries/libc.so.6",
        "libraries/libstdc++.so.6",
        "libraries/libutil.so.1",
    ] {
        assert!(contract.files.contains_key(Path::new(name)), "missing {name}");
    }
    assert_eq!(contract.args, ["--acp"]);
    assert_eq!(contract.native.as_ref().unwrap().entry, Path::new("auggie"));
    assert_eq!(contract.native.as_ref().unwrap().args, ["--acp"]);
    assert!(contract.files[Path::new("node")].executable);
    assert_eq!(
        contract.files[Path::new("node")].sha256,
        contract.files[Path::new("package/node")].sha256
    );
}

#[test]
fn acp_linux_auggie_install_root_is_private_and_never_repairs_shared_or_redirected_roots() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("new/auggie");
    prepare_install_root(&root).unwrap();
    assert_eq!(root.metadata().unwrap().mode() & 0o7777, 0o700);
    fs::set_permissions(&root, fs::Permissions::from_mode(0o775)).unwrap();
    assert!(prepare_install_root(&root).is_err());
    assert_eq!(root.metadata().unwrap().mode() & 0o7777, 0o775);
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    let redirected = directory.path().join("redirected");
    symlink(&root, &redirected).unwrap();
    assert!(prepare_install_root(&redirected).is_err());
    let shared = directory.path().join("shared");
    fs::create_dir(&shared).unwrap();
    fs::set_permissions(&shared, fs::Permissions::from_mode(0o775)).unwrap();
    assert!(prepare_install_root(&shared.join("auggie")).is_err());
}
