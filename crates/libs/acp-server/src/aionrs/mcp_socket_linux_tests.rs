use super::*;
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, FileTypeExt, PermissionsExt, symlink},
};

fn private() -> tempfile::TempDir {
    tempfile::Builder::new().permissions(fs::Permissions::from_mode(0o700)).tempdir().unwrap()
}

#[tokio::test]
async fn acp_linux_aionrs_long_broker_path_binds_and_cleans_up_its_pinned_socket() {
    let root = private();
    let directory = root.path().canonicalize().unwrap().join("a".repeat(120));
    fs::DirBuilder::new().mode(0o700).create(&directory).unwrap();
    let path = directory.join("m");
    let (_listener, lease) = bind(&path).unwrap();
    assert!(path.symlink_metadata().unwrap().file_type().is_socket());
    assert_eq!(path.symlink_metadata().unwrap().permissions().mode() & 0o7777, 0o600);
    drop(lease);
    assert!(!path.exists());
}

#[tokio::test]
async fn acp_linux_aionrs_broker_rejects_symlink_parent_and_existing_entry() {
    let root = private();
    let root = root.path().canonicalize().unwrap();
    let directory = root.join("state");
    fs::DirBuilder::new().mode(0o700).create(&directory).unwrap();
    symlink(&directory, root.join("alias")).unwrap();
    assert!(bind(&root.join("alias/m")).is_err());
    fs::write(directory.join("m"), "existing").unwrap();
    assert!(bind(&directory.join("m")).is_err());
    assert_eq!(fs::read_to_string(directory.join("m")).unwrap(), "existing");
}

#[tokio::test]
async fn acp_linux_aionrs_broker_cleanup_ignores_replaced_parent_and_socket() {
    let root = private();
    let root = root.path().canonicalize().unwrap();
    let directory = root.join("state");
    fs::DirBuilder::new().mode(0o700).create(&directory).unwrap();
    let (_listener, lease) = bind(&directory.join("m")).unwrap();
    fs::rename(&directory, root.join("moved")).unwrap();
    fs::DirBuilder::new().mode(0o700).create(&directory).unwrap();
    fs::write(directory.join("m"), "replacement-parent").unwrap();
    drop(lease);
    assert!(!root.join("moved/m").exists());
    assert_eq!(fs::read_to_string(directory.join("m")).unwrap(), "replacement-parent");
    fs::remove_file(directory.join("m")).unwrap();
    let (_listener, lease) = bind(&directory.join("m")).unwrap();
    fs::remove_file(directory.join("m")).unwrap();
    fs::write(directory.join("m"), "replacement-entry").unwrap();
    drop(lease);
    assert_eq!(fs::read_to_string(directory.join("m")).unwrap(), "replacement-entry");
}
