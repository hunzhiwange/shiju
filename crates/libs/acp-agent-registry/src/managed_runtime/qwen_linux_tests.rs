use super::*;

#[test]
fn acp_linux_qwen_manifest_limits_native_targets_and_keeps_host_discovery_closed() {
    let Profile::Reviewed(profile) = PROFILE else { panic!("missing Qwen profile") };
    assert!(profile.discover_host.is_none());
    assert_eq!(profile.supports_current_target(), LINUX_GNU);
    let review = manifest().unwrap();
    assert_eq!(review.args, ["--acp"]);
    assert_eq!(
        review.targets.keys().map(String::as_str).collect::<Vec<_>>(),
        ["aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"],
    );
}

#[test]
fn acp_linux_qwen_owned_commands_require_the_verified_runtime() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let runtime = root.join(manifest().unwrap().managed_revision);
    fs::create_dir(&runtime).unwrap();
    let launcher = runtime.join(LAUNCHER_NAME);
    fs::write(&launcher, LAUNCHER).unwrap();
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(discover(root).is_err());
    assert!(verify_launch(root, &launcher, &["--acp".into()]).is_err());
    for extra in ["--trust-workspace", "--shiju-model-source"] {
        let error = verify_launch(root, &launcher, &["--acp".into(), extra.into()]).unwrap_err();
        assert_eq!(error, "Unexpected fixed Qwen Linux launch");
    }
    let alias = directory.path().join("custom").join("qwen");
    fs::create_dir(alias.parent().unwrap()).unwrap();
    assert!(verify_launch(root, &alias, &["--acp".into()]).is_ok());
    std::os::unix::fs::symlink(&launcher, &alias).unwrap();
    let error = verify_launch(root, &alias, &["--acp".into()]).unwrap_err();
    assert_eq!(error, "Unexpected fixed Qwen Linux launch");
}

#[test]
fn acp_linux_qwen_rejects_cross_architecture_helpers() {
    let mut header = [0; 20];
    header[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    header[16] = 3;
    header[18] = 183;
    assert!(elf_matches(&header, 183));
    assert!(!elf_matches(&header, 62));
    header[5] = 2;
    assert!(!elf_matches(&header, 183));
}
