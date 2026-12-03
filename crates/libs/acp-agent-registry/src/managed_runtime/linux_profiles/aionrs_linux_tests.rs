use super::*;

fn fixture(root: &Path, target: &str) -> (Manifest, PathBuf, String) {
    let mut m = manifest().unwrap();
    let directory = root.join(&m.revision);
    fs::create_dir(&directory).unwrap();
    let machine = m.targets[target];
    let mut header = [0u8; 20];
    header[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    header[18..20].copy_from_slice(&machine.to_le_bytes());
    for name in ["aionrs", "aionrs-acp"] {
        fs::write(directory.join(name), header).unwrap();
        fs::set_permissions(directory.join(name), fs::Permissions::from_mode(0o700)).unwrap();
    }
    let digest = hex::encode(Sha256::digest(header));
    // Test-local review anchor; production intentionally has no reviewed engine yet.
    m.reviewed_engine_sha256.insert(target.into(), digest.clone());
    let receipt = serde_json::json!({
        "version":m.version, "target":target, "source_sha256":m.source_sha256,
        "patches":m.patches, "prepared_tree_sha256":m.prepared_tree_sha256,
        "sha256":digest, "engine_sha256":digest,
    });
    fs::write(directory.join("build-receipt.json"), serde_json::to_vec(&receipt).unwrap()).unwrap();
    (m, directory, digest)
}

#[test]
fn acp_linux_aionrs_discovery_binds_both_executables_and_source_provenance() {
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let (m, directory, digest) = fixture(&root, target);
        assert_eq!(
            verified_entry(&root, &m, target, &digest).unwrap(),
            Some(directory.join("aionrs-acp"))
        );
        assert!(verified_entry(&root, &m, target, &"0".repeat(64)).is_err());
        fs::write(directory.join("aionrs"), b"tampered").unwrap();
        assert!(verified_entry(&root, &m, target, &digest).is_err());
    }
}

#[test]
fn acp_linux_aionrs_discovery_rejects_foreign_target_and_receipt_redirection() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let (m, directory, digest) = fixture(&root, "x86_64-unknown-linux-gnu");
    assert!(verified_entry(&root, &m, "aarch64-unknown-linux-gnu", &digest).is_err());
    let receipt = directory.join("build-receipt.json");
    let original = fs::read(&receipt).unwrap();
    let mut value: serde_json::Value = serde_json::from_slice(&original).unwrap();
    value["patches"]["linux-readonly-entry.patch"] = "0".repeat(64).into();
    fs::write(&receipt, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(verified_entry(&root, &m, "x86_64-unknown-linux-gnu", &digest).is_err());
    fs::write(root.join("receipt"), original).unwrap();
    fs::remove_file(&receipt).unwrap();
    std::os::unix::fs::symlink(root.join("receipt"), &receipt).unwrap();
    assert!(verified_entry(&root, &m, "x86_64-unknown-linux-gnu", &digest).is_err());
}

#[test]
fn acp_linux_aionrs_source_install_is_distinct_from_old_unrestricted_runtime() {
    let m = manifest().unwrap();
    assert_ne!(m.revision, "aionrs-0.2.11-model-source-v3");
    assert_eq!(m.patches.len(), 4);
    let Profile::Reviewed(profile) = PROFILE else { panic!("source-pinned profile required") };
    assert!(profile.discover_host.is_some());
    let root = tempfile::tempdir().unwrap();
    assert!(
        verify_launch(
            root.path(),
            &root.path().join(&m.revision).join("aionrs-acp"),
            &["--override".into()]
        )
        .is_err()
    );
}

#[test]
fn acp_linux_aionrs_rejects_a_replaced_engine_even_with_a_matching_forged_receipt() {
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let (m, directory, digest) = fixture(&root, target);
        let engine = directory.join("aionrs");
        let mut substituted = fs::read(&engine).unwrap();
        substituted.extend_from_slice(b"different engine with the same native ELF header");
        fs::write(&engine, &substituted).unwrap();
        let receipt_path = directory.join("build-receipt.json");
        let mut receipt: serde_json::Value =
            serde_json::from_slice(&fs::read(&receipt_path).unwrap()).unwrap();
        receipt["engine_sha256"] = hex::encode(Sha256::digest(&substituted)).into();
        fs::write(&receipt_path, serde_json::to_vec(&receipt).unwrap()).unwrap();
        assert!(verified_entry(&root, &m, target, &digest).unwrap_err().contains("checksum"));
    }
}

#[test]
fn acp_linux_aionrs_no_engine_review_keeps_receipt_only_builds_out_of_production() {
    let production = manifest().unwrap();
    assert!(production.reviewed_engine_sha256.is_empty());
    assert!(!supports_target());
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let (_, _, digest) = fixture(&root, target);
        // All receipt fields and binary digests agree, but no independent review exists.
        assert!(
            verified_entry(&root, &production, target, &digest)
                .unwrap_err()
                .contains("independently reviewed")
        );
    }
}
