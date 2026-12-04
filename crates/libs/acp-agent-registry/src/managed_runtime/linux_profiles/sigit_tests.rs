use super::*;

#[test]
fn sigit_linux_source_receipt_does_not_enable_install_or_discovery() {
    let manifest: Manifest = serde_json::from_str(MANIFEST).unwrap();
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        assert!(reviewed_for(&manifest, target).unwrap().is_none());
    }
    assert!(!supports_target());
    assert!(!unix_mcp_reviewed());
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

#[test]
fn sigit_linux_mcp_requires_separate_approval_on_both_architectures() {
    let mut manifest: Manifest = serde_json::from_str(MANIFEST).unwrap();
    manifest.revision = UNIX_MCP_REVISION.into();
    let approval = |target, loader| {
        let mut files = serde_json::Map::new();
        for name in ["package/sigit", loader, "LICENSE", "NOTICE", "build-receipt.json"] {
            files.insert(name.to_owned(), serde_json::json!({
                "sha256": "a".repeat(64),
                "executable": name == "package/sigit" || name == loader,
            }));
        }
        serde_json::from_value::<Approval>(serde_json::json!({
            "isolation_receipt_sha256": "b".repeat(64),
            "unix_mcp_isolation_receipt_sha256": "c".repeat(64),
            "runtime": {
                "revision": UNIX_MCP_REVISION, "version": "1.7.10", "target": target,
                "entry": "package/sigit", "args": ["--acp"], "files": files,
            }
        })).unwrap()
    };
    let arm = "aarch64-unknown-linux-gnu";
    let x64 = "x86_64-unknown-linux-gnu";
    manifest.reviewed_runtimes.insert(arm.into(), approval(arm, "libraries/ld-linux-aarch64.so.1"));
    assert!(!unix_mcp_approvals(&manifest));
    manifest.reviewed_runtimes.insert(x64.into(), approval(x64, "libraries/ld-linux-x86-64.so.2"));
    assert!(unix_mcp_approvals(&manifest));
    manifest.reviewed_runtimes.get_mut(x64).unwrap().unix_mcp_isolation_receipt_sha256 =
        Some("b".repeat(64));
    assert!(!unix_mcp_approvals(&manifest));
}
