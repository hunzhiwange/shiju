use super::*;
use std::os::unix::fs::symlink;

#[test]
fn acp_linux_kilocode_maps_only_pinned_architectures() {
    let manifest = manifest().unwrap();
    for (arch, key, machine) in [("x86_64", "x64", 62), ("aarch64", "arm64", 183)] {
        let (platform, target) = target(&manifest, arch).unwrap();
        assert_eq!(platform, key);
        assert_eq!(target.machine, machine);
        assert_eq!(target.patched_sha256.len(), 64);
    }
    assert!(target(&manifest, "riscv64").is_none());
    let Profile::Reviewed(profile) = PROFILE else { panic!("expected a fixed installer") };
    assert!(profile.discover_host.is_none());
}

#[test]
fn acp_linux_kilocode_rejects_tampered_wrong_arch_and_redirected_entry() {
    let root = tempfile::tempdir().unwrap();
    let manifest = manifest().unwrap();
    let (_, x64) = target(&manifest, "x86_64").unwrap();
    let (_, arm64) = target(&manifest, "aarch64").unwrap();
    assert_eq!(verified_entry(root.path(), &manifest, x64).unwrap(), None);
    let entry = root.path().join(&manifest.revision).join(&manifest.entry);
    fs::create_dir_all(entry.parent().unwrap()).unwrap();

    let mut bytes = [0u8; 20];
    bytes[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    bytes[18..20].copy_from_slice(&62u16.to_le_bytes());
    fs::write(&entry, bytes).unwrap();
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o700)).unwrap();
    let fixture = Target {
        rust_arch: "x86_64".into(),
        machine: 62,
        tarball: x64.tarball.clone(),
        patched_sha256: hex::encode(Sha256::digest(bytes)),
    };
    assert_eq!(
        verified_entry(root.path(), &manifest, &fixture).unwrap(),
        Some(entry.canonicalize().unwrap())
    );
    assert!(verified_entry(root.path(), &manifest, x64).unwrap_err().contains("checksum"));
    assert!(verified_entry(root.path(), &manifest, arm64).unwrap_err().contains("architecture"));

    let moved = root.path().join("outside");
    fs::rename(&entry, &moved).unwrap();
    symlink(moved, &entry).unwrap();
    assert!(verified_entry(root.path(), &manifest, x64).unwrap_err().contains("path"));
}

#[test]
fn acp_linux_kilocode_refuses_stale_managed_paths_and_argument_overrides() {
    let root = tempfile::tempdir().unwrap();
    let manifest = manifest().unwrap();
    let wrong = root.path().join(&manifest.revision).join(&manifest.entry);
    assert!(verify_launch(root.path(), &wrong, &["acp".into()]).unwrap_err().contains("arguments"));
    let stale = root.path().join("kilocode-7.8.18-model-source-v2").join(&manifest.entry);
    let pure = ["acp".to_owned(), "--pure".to_owned()];
    assert!(verify_launch(root.path(), &stale, &pure).is_err());
    assert!(verify_launch(root.path(), Path::new("/opt/custom/kilocode"), &["acp".into()]).is_ok());
}
