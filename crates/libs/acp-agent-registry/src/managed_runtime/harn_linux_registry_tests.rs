use super::*;

#[test]
fn linux_harn_install_and_discovery_require_independent_native_review() {
    let manifest = manifest().unwrap();
    assert!(manifest.reviewed_engine_sha256.is_empty());
    assert!(manifest.reviewed_install_targets.is_empty());
    for target in ["aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"] {
        assert!(engine_pin(&manifest, target).is_err());
    }
    assert!(!supports_target());
    let root = tempfile::tempdir().unwrap();
    assert!(discover(root.path()).is_err());
}

#[test]
fn linux_harn_receipt_or_candidate_directory_cannot_self_authorize() {
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join(manifest().unwrap().directory);
    fs::create_dir(&runtime).unwrap();
    fs::write(
        runtime.join("build-receipt.json"),
        r#"{"target":"aarch64-unknown-linux-gnu","engine_sha256":"attacker"}"#,
    )
    .unwrap();
    assert!(discover(root.path()).is_err());
    assert!(verify_launch(root.path(), &runtime.join("harn"), &[]).is_err());
    assert!(verify_launch(root.path(), Path::new("/external/harn"), &[]).is_ok());
}

#[test]
fn linux_harn_review_rejects_invalid_or_missing_engine_digest() {
    for digest in ["".into(), "0".repeat(64), "A".repeat(64), "a".repeat(63)] {
        let target = "aarch64-unknown-linux-gnu";
        let mut manifest = manifest().unwrap();
        manifest.reviewed_install_targets.push(target.into());
        manifest.reviewed_engine_sha256.insert(target.into(), digest);
        assert!(engine_pin(&manifest, target).is_err());
    }
}

#[test]
fn linux_harn_model_discovery_requires_its_separate_isolation_review() {
    let mut manifest = manifest().unwrap();
    assert!(!model_reviewed(&manifest));
    manifest.reviewed_install_targets.push(target());
    manifest.reviewed_engine_sha256.insert(target(), "a".repeat(64));
    assert!(engine_pin(&manifest, &target()).is_ok());
    assert!(!model_reviewed(&manifest));
    let root = tempfile::tempdir().unwrap();
    assert!(discover_model(root.path()).unwrap().is_none());
    assert!(runtime::linux_native_only("harn"));
}
