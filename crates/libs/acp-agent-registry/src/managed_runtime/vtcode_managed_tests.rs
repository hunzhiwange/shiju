use super::*;
use std::os::unix::fs::symlink;

fn candidate(target: &str) -> (tempfile::TempDir, Manifest, Review) {
    let directory = tempfile::tempdir().unwrap();
    fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let mut elf = vec![0u8; 20];
    elf[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    elf[16..18].copy_from_slice(&2u16.to_le_bytes());
    elf[18..20].copy_from_slice(
        &(if target.starts_with("x86_64") { 62u16 } else { 183u16 }).to_le_bytes(),
    );
    let binary_hash = hex::encode(Sha256::digest(&elf));
    let manifest = manifest().unwrap();
    let build = serde_json::json!({"version": manifest.version, "source": manifest.managed_source_candidate,
        "patched_tree_sha256": manifest.managed_source_candidate["patched_tree_sha256"],
        "target": target, "executable_sha256": binary_hash});
    let build = serde_json::to_vec(&build).unwrap();
    let build_hash = hex::encode(Sha256::digest(&build));
    let isolation = serde_json::json!({"target":target, "executable_sha256":binary_hash,
        "build_receipt_sha256":build_hash, "non_root":true, "checks": {
        "bubblewrap":true,"user_namespace":true,"seccomp":true,"readonly_config":true,
        "unix_relay":true,"revocation":true,"cleanup":true}});
    let isolation = serde_json::to_vec(&isolation).unwrap();
    let review = Review {
        executable_sha256: Some(binary_hash),
        build_receipt_sha256: Some(build_hash),
        isolation_receipt_sha256: Some(hex::encode(Sha256::digest(&isolation))),
    };
    for (name, bytes) in
        [("vtcode", elf), ("build-receipt.json", build), ("isolation-receipt.json", isolation)]
    {
        fs::write(directory.path().join(name), bytes).unwrap();
        fs::set_permissions(
            directory.path().join(name),
            fs::Permissions::from_mode(if name == "vtcode" { 0o700 } else { 0o600 }),
        )
        .unwrap();
    }
    (directory, manifest, review)
}

#[test]
fn acp_linux_vtcode_managed_requires_reviewed_build_and_isolation_for_each_target() {
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        let (directory, manifest, mut review) = candidate(target);
        verify_payload(directory.path(), &manifest, &review, target).unwrap();
        review.isolation_receipt_sha256 = None;
        assert!(
            verify_payload(directory.path(), &manifest, &review, target)
                .unwrap_err()
                .contains("complete release review")
        );
    }
    let manifest = manifest().unwrap();
    assert!(manifest.managed_runtime.targets.values().all(|review| !reviewed(review)));
    assert!(discover(tempfile::tempdir().unwrap().path()).unwrap().is_none());
}

#[test]
fn acp_linux_vtcode_managed_rejects_tampered_receipts_redirected_and_extra_files() {
    let target = "x86_64-unknown-linux-gnu";
    let (directory, manifest, review) = candidate(target);
    fs::write(directory.path().join("build-receipt.json"), b"{}").unwrap();
    assert!(
        verify_payload(directory.path(), &manifest, &review, target)
            .unwrap_err()
            .contains("checksum")
    );
    let (directory, manifest, review) = candidate(target);
    let binary = directory.path().join("vtcode");
    fs::rename(&binary, directory.path().join("redirected")).unwrap();
    symlink(directory.path().join("redirected"), &binary).unwrap();
    assert!(verify_payload(directory.path(), &manifest, &review, target).is_err());
    let (directory, manifest, review) = candidate(target);
    fs::write(directory.path().join("extra"), b"unreviewed").unwrap();
    assert!(
        verify_payload(directory.path(), &manifest, &review, target)
            .unwrap_err()
            .contains("Unexpected")
    );
}

#[test]
fn acp_linux_vtcode_managed_rejects_wrong_receipt_target_and_writable_payload() {
    let (directory, manifest, review) = candidate("x86_64-unknown-linux-gnu");
    assert!(
        verify_payload(directory.path(), &manifest, &review, "aarch64-unknown-linux-gnu")
            .unwrap_err()
            .contains("identity or isolation")
    );
    fs::set_permissions(directory.path().join("vtcode"), fs::Permissions::from_mode(0o722))
        .unwrap();
    assert!(
        verify_payload(directory.path(), &manifest, &review, "x86_64-unknown-linux-gnu")
            .unwrap_err()
            .contains("metadata")
    );
}

#[test]
fn acp_linux_vtcode_managed_rejects_negative_isolation_even_with_matching_digest() {
    let target = "aarch64-unknown-linux-gnu";
    let (directory, manifest, mut review) = candidate(target);
    let path = directory.path().join("isolation-receipt.json");
    let mut isolation: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    isolation["checks"]["seccomp"] = Value::Bool(false);
    let content = serde_json::to_vec(&isolation).unwrap();
    fs::write(&path, &content).unwrap();
    review.isolation_receipt_sha256 = Some(hex::encode(Sha256::digest(content)));
    assert!(
        verify_payload(directory.path(), &manifest, &review, target)
            .unwrap_err()
            .contains("identity or isolation")
    );
}

#[test]
fn acp_linux_vtcode_managed_publishes_only_a_verified_private_copy() {
    let target = "x86_64-unknown-linux-gnu";
    let (package, manifest, review) = candidate(target);
    let root = tempfile::tempdir().unwrap();
    install_packaged(root.path(), package.path(), &manifest, &review, target).unwrap();
    let installed = root.path().join(&manifest.managed_runtime.directory);
    verify_payload(&installed, &manifest, &review, target).unwrap();
    assert_eq!(installed.metadata().unwrap().mode() & 0o777, 0o700);
    assert_eq!(installed.join("vtcode").metadata().unwrap().mode() & 0o777, 0o700);
    assert_eq!(installed.join("build-receipt.json").metadata().unwrap().mode() & 0o777, 0o600);
    fs::write(package.path().join("vtcode"), b"damaged package").unwrap();
    let fresh = tempfile::tempdir().unwrap();
    assert!(install_packaged(fresh.path(), package.path(), &manifest, &review, target).is_err());
    assert!(!fresh.path().join(&manifest.managed_runtime.directory).exists());
    // A failed independent installation cannot replace the earlier valid copy.
    verify_payload(&installed, &manifest, &review, target).unwrap();
}

#[test]
fn acp_linux_vtcode_managed_rejects_each_tampered_installed_member() {
    let target = target();
    let (package, manifest, review) = candidate(&target);
    let root = tempfile::tempdir().unwrap();
    install_packaged(root.path(), package.path(), &manifest, &review, &target).unwrap();
    let installed = root.path().join(&manifest.managed_runtime.directory);

    for name in ["vtcode", "build-receipt.json", "isolation-receipt.json"] {
        let path = installed.join(name);
        let original = fs::read(&path).unwrap();
        let mut changed = original.clone();
        *changed.last_mut().unwrap() ^= 1;
        fs::write(&path, changed).unwrap();
        let error = verify_payload(&installed, &manifest, &review, &target).unwrap_err();
        assert!(error.contains("checksum mismatch"), "unexpected result for {name}: {error}");
        fs::write(path, original).unwrap();
        verify_payload(&installed, &manifest, &review, &target).unwrap();
    }
}
