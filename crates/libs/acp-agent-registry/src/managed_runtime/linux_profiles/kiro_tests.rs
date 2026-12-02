use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

#[test]
fn acp_linux_kiro_only_pinned_gnu_install_targets() {
    let manifest = manifest().unwrap();
    assert_eq!(manifest.native_args, ["acp", "--agent-engine", "v3", "--auth-method", "cli"]);
    assert_eq!(
        manifest.targets.keys().map(String::as_str).collect::<Vec<_>>(),
        ["aarch64", "x86_64"]
    );
    assert_eq!(manifest.targets["x86_64"].elf_machine, 62);
    assert_eq!(manifest.targets["aarch64"].elf_machine, 183);
    let launcher =
        include_bytes!("../../../../../../patches/acp-model-source/kiro/launcher_linux.py");
    assert_eq!(hex::encode(Sha256::digest(launcher)), manifest.launcher_sha256);
    assert_eq!(PROFILE.install_supported(), Some(LINUX_GNU));
}

#[test]
fn acp_linux_kiro_rejects_changed_or_redirected_artifacts() {
    let directory = tempfile::tempdir().unwrap();
    let directory = directory.path();
    fs::create_dir(directory.join("engine")).unwrap();
    let node = directory.join("engine/node");
    let mut elf = [0; 64];
    elf[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    elf[16] = 3;
    elf[18] = 62;
    elf[20] = 1;
    elf[52] = 64;
    fs::write(&node, elf).unwrap();
    fs::set_permissions(&node, fs::Permissions::from_mode(0o700)).unwrap();
    let digest = hex::encode(Sha256::digest(elf));
    assert!(verify_file(directory, "engine/node", &digest, true, Some(62)).is_ok());
    assert!(verify_file(directory, "engine/node", &digest, true, Some(183)).is_err());
    elf[63] = 1;
    fs::write(&node, elf).unwrap();
    assert!(verify_file(directory, "engine/node", &digest, true, Some(62)).is_err());
    elf[63] = 0;
    fs::write(&node, elf).unwrap();
    fs::rename(directory.join("engine"), directory.join("original")).unwrap();
    symlink(directory.join("original"), directory.join("engine")).unwrap();
    assert!(verify_file(directory, "engine/node", &digest, true, Some(62)).is_err());
}

#[test]
fn acp_linux_kiro_rejects_stale_managed_entry_and_preserves_custom_commands() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("acp-runtime");
    let stale = root.join("kiro-3.0.0-model-source-v2/kiro-cli");
    assert!(verify_launch(&root, &stale, &["acp".into()]).is_err());
    let custom = directory.path().join("custom/kiro-cli");
    assert!(verify_launch(&root, &custom, &["acp".into()]).is_ok());
}
