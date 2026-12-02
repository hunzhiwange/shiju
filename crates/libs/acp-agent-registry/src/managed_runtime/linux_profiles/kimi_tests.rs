use super::{PROFILE, Profile, directory, discover, manifest, verify_entry, verify_launch};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
};

#[test]
fn acp_linux_kimi_native_install_contract_keeps_host_entry_gated() {
    let Profile::Reviewed(profile) = PROFILE else { panic!("expected fixed installer") };
    assert!(profile.discover_host.is_none());
    assert_eq!(
        profile.supports_current_target(),
        cfg!(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))
    );
    let item = manifest().unwrap();
    assert_eq!(item.args, ["acp"]);
    assert_eq!(item.targets.keys().map(String::as_str).collect::<Vec<_>>(), ["aarch64", "x86_64"]);
}

#[test]
fn acp_linux_kimi_fixed_paths_reject_missing_and_other_architecture() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let item = manifest().unwrap();
    for arch in item.targets.keys() {
        let command = root.join(directory(&item.version, arch)).join("kimi");
        assert!(verify_launch(root, &command, &["acp".into()]).is_err());
    }
    assert!(verify_launch(root, Path::new("/opt/custom/kimi"), &["acp".into()]).is_ok());
    if cfg!(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64"))) {
        assert!(discover(root).unwrap().is_none());
        let runtime = root.join(directory(&item.version, std::env::consts::ARCH));
        symlink(root, runtime).unwrap();
        assert!(discover(root).is_err());
    }
}

#[test]
fn acp_linux_kimi_rejects_replaced_or_linked_executable() {
    let temp = tempfile::tempdir().unwrap();
    let entry = temp.path().join("kimi");
    let original = b"fixed Kimi fixture";
    let digest = hex::encode(Sha256::digest(original));
    fs::write(&entry, original).unwrap();
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(verify_entry(temp.path(), &entry, &digest).is_ok());

    fs::write(&entry, b"different executable").unwrap();
    assert!(verify_entry(temp.path(), &entry, &digest).is_err());
    let moved = entry.with_extension("moved");
    fs::rename(&entry, &moved).unwrap();
    fs::write(&moved, original).unwrap();
    symlink(&moved, &entry).unwrap();
    assert!(verify_entry(temp.path(), &entry, &digest).is_err());
    fs::remove_file(&entry).unwrap();
    fs::hard_link(&moved, &entry).unwrap();
    assert!(verify_entry(temp.path(), &entry, &digest).is_err());
}

#[test]
fn acp_linux_kimi_rejects_a_staged_supplier_self_update() {
    let temp = tempfile::tempdir().unwrap();
    let entry = temp.path().join("kimi");
    let original = b"fixed Kimi fixture";
    fs::write(&entry, original).unwrap();
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o700)).unwrap();
    fs::create_dir(temp.path().join(".staging")).unwrap();
    assert!(verify_entry(temp.path(), &entry, &hex::encode(Sha256::digest(original))).is_err());
}
