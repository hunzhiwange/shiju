use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

#[test]
fn cortex_linux_manifest_pins_both_native_architectures() {
    let manifest = Manifest::load().unwrap();
    assert_eq!(manifest.entry, "cortex");
    assert_eq!(manifest.args, ["acp", "serve"]);
    assert_eq!(manifest.targets.len(), 2);
    let x86 = &manifest.targets["x86_64"];
    let arm = &manifest.targets["aarch64"];
    assert_ne!(x86.native_sha256, arm.native_sha256);
    for (architecture, target) in &manifest.targets {
        assert!(target.archive_url.starts_with("https://sfc-repo.snowflakecomputing.com/"));
        assert_eq!(hex::decode(&target.archive_sha256).unwrap().len(), 32);
        assert_eq!(hex::decode(&target.native_sha256).unwrap().len(), 32);
        assert!(manifest.directory(architecture).ends_with(&format!("-{architecture}-native")));
    }
}

#[test]
fn cortex_linux_rejects_modified_and_redirected_executables() {
    let temp = tempfile::tempdir().unwrap();
    let entry = temp.path().join("cortex");
    fs::write(&entry, b"fixed executable").unwrap();
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o700)).unwrap();
    let expected = hex::encode(Sha256::digest(b"fixed executable"));
    verify_executable(&entry, &expected).unwrap();

    let alias = temp.path().join("alias");
    symlink(&entry, &alias).unwrap();
    assert!(verify_executable(&alias, &expected).is_err());
    fs::write(&entry, b"changed executable").unwrap();
    assert_eq!(
        verify_executable(&entry, &expected).unwrap_err(),
        "Cortex Code executable checksum mismatch"
    );
}

#[test]
fn cortex_linux_rejects_other_architecture_and_modified_arguments_for_owned_entries() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let manifest = Manifest::load().unwrap();
    let other_arch = if std::env::consts::ARCH == "x86_64" { "aarch64" } else { "x86_64" };
    let wrong_target = root.join(manifest.directory(other_arch)).join(&manifest.entry);
    assert!(verify_launch(root, &wrong_target, &manifest.args).is_err());

    let own_entry = root.join(manifest.directory(std::env::consts::ARCH)).join(&manifest.entry);
    assert!(verify_launch(root, &own_entry, &["--version".into()]).is_err());
    assert!(verify_launch(root, &root.join("custom/cortex"), &[]).is_ok());
}
