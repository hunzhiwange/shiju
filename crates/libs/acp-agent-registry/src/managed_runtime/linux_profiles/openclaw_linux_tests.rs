use super::*;

#[test]
fn acp_linux_openclaw_manifest_pins_both_gnu_targets() {
    let manifest: PlatformManifest = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest.targets.len(), 2);
    for (triple, machine) in [("x86_64-unknown-linux-gnu", 62), ("aarch64-unknown-linux-gnu", 183)]
    {
        let target = &manifest.targets[triple];
        assert_eq!(target.elf_machine, machine);
        assert_eq!(target.native_packages.len(), 3);
        for package in target.native_packages.values() {
            assert!(package.integrity.starts_with("sha512-"));
            assert_eq!(package.files.len(), 1);
            assert!(package.files.values().all(|sha| sha.len() == 64));
        }
    }
    assert_eq!(crate::builtin_agent_install_supported(AGENT), managed_runtime::LINUX_GNU);
    assert!(managed_runtime::linux_native_only(AGENT));
    assert!(matches!(PROFILE, Profile::Reviewed(profile) if profile.discover_host.is_none()));
}

#[test]
fn acp_linux_openclaw_native_verifier_rejects_cross_architecture_and_corruption() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let package = root.join("node_modules/native");
    fs::create_dir_all(&package).unwrap();
    fs::write(package.join("package.json"), r#"{"name":"native","version":"1.0.0"}"#).unwrap();
    let lock = root.join("package-lock.json");
    let lock_body = r#"{"packages":{"node_modules/native":{"integrity":"sha512-fixed"}}}"#;
    fs::write(&lock, lock_body).unwrap();
    let mut bytes = [0; 64];
    bytes[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    bytes[16..20].copy_from_slice(&[3, 0, 183, 0]);
    let entry = package.join("native.node");
    fs::write(&entry, bytes).unwrap();
    let mut target = Target {
        elf_machine: 183,
        native_packages: BTreeMap::from([(
            "native".into(),
            NativePackage {
                version: "1.0.0".into(),
                integrity: "sha512-fixed".into(),
                files: BTreeMap::from([("native.node".into(), hex::encode(Sha256::digest(bytes)))]),
            },
        )]),
    };
    assert!(verify_native(&root, &target).is_ok());

    target.elf_machine = 62;
    assert!(verify_native(&root, &target).unwrap_err().contains("architecture"));
    target.elf_machine = 183;
    bytes[63] = 1;
    fs::write(&entry, bytes).unwrap();
    assert!(verify_native(&root, &target).unwrap_err().contains("checksum"));
    fs::write(&lock, "{}").unwrap();
    assert!(verify_native(&root, &target).unwrap_err().contains("identity"));

    fs::write(&lock, lock_body).unwrap();
    let moved = root.join("redirected.node");
    fs::rename(&entry, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &entry).unwrap();
    assert!(verify_native(&root, &target).unwrap_err().contains("redirected"));
}

#[test]
fn acp_linux_openclaw_builtin_gate_keeps_explicit_native_commands() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let contract = managed_runtime::contract(AGENT).unwrap();
    let directory = root.join(revision(&contract));
    assert!(discover(root).unwrap().is_none());
    let args = ["acp".into()];
    assert!(verify_launch(root, &root.join("external-openclaw"), &args).is_ok());
    assert!(verify_launch(root, &directory.join(ENTRY), &["acp".into(), "--url".into()]).is_err());
    assert!(verify_launch(root, &directory.join(ENTRY), &args).is_err());
    std::os::unix::fs::symlink(root, &directory).unwrap();
    assert!(discover(root).is_err());
}
