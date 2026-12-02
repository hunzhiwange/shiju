use super::*;

#[test]
fn acp_linux_snow_pins_distinct_native_helpers() {
    let manifest = manifest().unwrap();
    let (x86_machine, x86) = target(&manifest, "x86_64").unwrap();
    let (arm_machine, arm) = target(&manifest, "aarch64").unwrap();
    assert_eq!((x86_machine, arm_machine), (62, 183));
    assert_eq!(x86.package, "@vscode/ripgrep-linux-x64");
    assert_eq!(arm.package, "@vscode/ripgrep-linux-arm64");
    assert_ne!(x86.sha256, arm.sha256);
    assert!(target(&manifest, "riscv64").is_none());
}

#[test]
fn acp_linux_snow_rejects_wrong_architecture_and_tampering() {
    let mut bytes = [0; 64];
    bytes[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    bytes[18..20].copy_from_slice(&62u16.to_le_bytes());
    let digest = hex::encode(Sha256::digest(bytes));

    assert!(verify_helper(&bytes, 62, &digest).is_ok());
    assert!(verify_helper(&bytes, 183, &digest).unwrap_err().contains("architecture"));
    bytes[63] = 1;
    assert!(verify_helper(&bytes, 62, &digest).unwrap_err().contains("checksum"));
}

#[test]
fn acp_linux_snow_rejects_redirected_files_and_owned_argument_overrides() {
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().canonicalize().unwrap().join(REVISION);
    fs::create_dir(&runtime).unwrap();
    let path = runtime.join("projection.mjs");
    fs::write(&path, "fixed").unwrap();
    std::os::unix::fs::symlink(&path, runtime.join("redirected.mjs")).unwrap();
    assert!(read_file(&runtime, "projection.mjs", false).is_ok());
    assert!(read_file(&runtime, "redirected.mjs", false).is_err());
    assert!(verify_launch(root.path(), &runtime.join(LINK), &["--help".into()]).is_err());
    assert!(verify_launch(root.path(), Path::new("/usr/local/bin/custom-snow"), &[]).is_ok());
}
