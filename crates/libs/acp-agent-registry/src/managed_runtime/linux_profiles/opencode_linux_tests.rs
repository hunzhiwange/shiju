use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

#[test]
fn acp_linux_opencode_pins_only_the_reviewed_native_architectures() {
    let manifest = manifest().unwrap();
    assert_eq!(manifest.version, "1.19.5");
    for (arch, machine, package) in
        [("x86_64", 62, "opencode-linux-x64-baseline"), ("aarch64", 183, "opencode-linux-arm64")]
    {
        let (actual, target) = target(&manifest, arch).unwrap();
        assert_eq!(actual, machine);
        assert_eq!(target.package, package);
        assert_eq!(target.patched_sha256.len(), 64);
    }
    assert!(target(&manifest, "riscv64").is_none());
    let Profile::Reviewed(profile) = PROFILE else { panic!("expected a reviewed profile") };
    assert!(profile.discover_host.is_none());
}

#[test]
fn acp_linux_opencode_checks_header_digest_and_executable_path() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let manifest = manifest().unwrap();
    let (_, release) = target(&manifest, "x86_64").unwrap();
    assert_eq!(verified_entry(root, &manifest, 62, &release.patched_sha256).unwrap(), None);
    let entry = root.join(&manifest.revision).join(ENTRY);
    fs::create_dir_all(entry.parent().unwrap()).unwrap();
    let mut elf = [0; 64];
    elf[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    elf[16..18].copy_from_slice(&2u16.to_le_bytes());
    elf[18..20].copy_from_slice(&62u16.to_le_bytes());
    elf[20..24].copy_from_slice(&1u32.to_le_bytes());
    elf[52..54].copy_from_slice(&64u16.to_le_bytes());
    fs::write(&entry, elf).unwrap();
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o700)).unwrap();
    let digest = hex::encode(Sha256::digest(elf));
    assert_eq!(
        verified_entry(root, &manifest, 62, &digest).unwrap(),
        Some(entry.canonicalize().unwrap())
    );
    assert!(verified_entry(root, &manifest, 183, &digest).unwrap_err().contains("architecture"));
    assert!(
        verified_entry(root, &manifest, 62, &release.patched_sha256)
            .unwrap_err()
            .contains("checksum")
    );
    let outside = root.join("outside");
    fs::rename(&entry, &outside).unwrap();
    symlink(outside, &entry).unwrap();
    assert!(verified_entry(root, &manifest, 62, &digest).unwrap_err().contains("Unsafe"));
}

#[test]
fn acp_linux_opencode_rejects_managed_argument_overrides_and_stale_entries() {
    let root = tempfile::tempdir().unwrap();
    let revision = manifest().unwrap().revision;
    let entry = root.path().join(revision).join(ENTRY);
    let wrong = ["acp".into(), "--help".into()];
    assert!(verify_launch(root.path(), &entry, &wrong).unwrap_err().contains("arguments"));
    let args = ["acp".into()];
    let stale = root.path().join("opencode-1.19.5-model-source-v2").join(ENTRY);
    assert!(verify_launch(root.path(), &stale, &args).is_err());
    assert!(verify_launch(root.path(), Path::new("/opt/custom/opencode"), &args).is_ok());
}
