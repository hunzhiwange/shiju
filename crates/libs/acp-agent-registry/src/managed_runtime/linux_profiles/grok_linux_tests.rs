use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

#[test]
fn acp_linux_grok_manifest_pins_native_entry_for_both_architectures() {
    let manifest = manifest().unwrap();
    assert_eq!(manifest.args, ["agent", "stdio"]);
    assert_eq!(manifest.bin, "bin/grok");
    assert_eq!(manifest.targets.len(), 2);
    assert_ne!(manifest.targets["x86_64"].sha256, manifest.targets["aarch64"].sha256);
    for arch in ["x86_64", "aarch64"] {
        assert_eq!(hex::decode(&manifest.targets[arch].sha256).unwrap().len(), 32);
    }
    assert_eq!(
        PROFILE.install_supported(),
        Some(cfg!(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))),
    );
}

#[test]
fn acp_linux_grok_verifier_rejects_substituted_or_redirected_entry() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("runtime");
    let bin = directory.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let executable = bin.join("grok");
    let bytes = b"fixed artifact fixture";
    let digest = hex::encode(Sha256::digest(bytes));
    fs::write(&executable, bytes).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(
        verified_entry(&directory, "bin/grok", &digest).unwrap(),
        executable.canonicalize().unwrap(),
    );
    fs::write(&executable, b"different artifact").unwrap();
    assert!(verified_entry(&directory, "bin/grok", &digest).is_err());
    fs::write(&executable, bytes).unwrap();
    let renamed = directory.join("native-bin");
    fs::rename(&bin, &renamed).unwrap();
    symlink(&renamed, &bin).unwrap();
    assert!(verified_entry(&directory, "bin/grok", &digest).is_err());
}

#[test]
fn acp_linux_grok_discovery_and_launch_share_the_owned_entry_gate() {
    let root = tempfile::tempdir().unwrap();
    let manifest = manifest().unwrap();
    let entry = root.path().join(&manifest.directory).join(&manifest.bin);

    if manifest.target().is_ok() {
        assert_eq!(discover(root.path()).unwrap(), None);
        fs::create_dir_all(entry.parent().unwrap()).unwrap();
        fs::write(&entry, b"tampered cached executable").unwrap();
        fs::set_permissions(&entry, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(discover(root.path()).is_err());
    }
    assert!(verify_launch(root.path(), &entry, &manifest.args).is_err());
    assert!(verify_launch(root.path(), &root.path().join("custom-grok"), &[]).is_ok());
}
