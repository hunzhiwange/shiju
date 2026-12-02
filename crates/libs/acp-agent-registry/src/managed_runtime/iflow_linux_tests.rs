use super::*;
use std::os::unix::fs::symlink;

#[test]
fn acp_linux_iflow_rejects_redirected_npm_bin_directory() {
    let root = tempfile::tempdir().unwrap();
    let modules = root.path().canonicalize().unwrap();
    let entry = modules.join("entry.js");
    fs::write(&entry, b"fixture").unwrap();
    let bin = modules.join(".bin");
    fs::create_dir(&bin).unwrap();
    symlink("../entry.js", bin.join("iflow")).unwrap();

    assert!(verify_shim(&modules, &entry).is_err());
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(verify_shim(&modules, &entry).is_ok());

    let redirected = modules.join("redirected");
    fs::rename(&bin, &redirected).unwrap();
    symlink(&redirected, &bin).unwrap();
    assert_eq!(bin.join("iflow").canonicalize().unwrap(), entry);
    assert!(verify_shim(&modules, &entry).is_err());
}
