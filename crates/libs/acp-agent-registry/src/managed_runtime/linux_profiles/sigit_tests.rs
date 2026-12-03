use super::*;

#[test]
fn sigit_linux_source_receipt_does_not_enable_install_or_discovery() {
    let manifest: Manifest = serde_json::from_str(MANIFEST).unwrap();
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        assert!(reviewed_for(&manifest, target).unwrap().is_none());
    }
    assert!(!supports_target());
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("build-receipt.json"), r#"{"managed_launch":true}"#).unwrap();
    assert!(discover(root.path()).unwrap().is_none());
    assert!(verify_launch(root.path(), &root.path().join("sigit"), &["--acp".into()]).is_err());
}

#[test]
fn sigit_linux_approval_requires_isolation_and_complete_fixed_entry() {
    let mut manifest: Manifest = serde_json::from_str(MANIFEST).unwrap();
    let target = "x86_64-unknown-linux-gnu";
    let approval: Approval = serde_json::from_value(serde_json::json!({
        "isolation_receipt_sha256": "0".repeat(64),
        "runtime": {"revision":manifest.revision,"version":manifest.version,"target":target,
            "entry":"package/sigit","args":["--acp"],"files":{}}
    }))
    .unwrap();
    manifest.reviewed_runtimes.insert(target.into(), approval);
    assert!(reviewed_for(&manifest, target).is_err());
    assert!(!digest(&"0".repeat(64)));
    assert!(!digest(&"A".repeat(64)));
}
