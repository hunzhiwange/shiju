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
    for revision in [READ_ONLY_REVISION, UNIX_MCP_REVISION] {
        let candidate = root.path().join(revision);
        std::fs::create_dir(&candidate).unwrap();
        std::fs::write(candidate.join("build-receipt.json"), r#"{"managed_launch":true}"#).unwrap();
    }
    assert!(discover(root.path()).unwrap().is_none());
    assert!(discover_unix_mcp(root.path()).unwrap().is_none());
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

const ARM: &str = "aarch64-unknown-linux-gnu";
const AMD: &str = "x86_64-unknown-linux-gnu";

fn mcp_review(source: &CandidateSource, target: &str, loader: &str) -> serde_json::Value {
    let files: BTreeMap<_, _> =
        ["package/sigit", loader, "LICENSE", "NOTICE", "build-receipt.json"]
            .into_iter()
            .map(|name| {
                (
                    name,
                    serde_json::json!({
                        "sha256": "a".repeat(64),
                        "executable": name == "package/sigit" || name == loader,
                    }),
                )
            })
            .collect();
    serde_json::json!({
        "prepared_tree_sha256": source.unix_mcp_candidate.prepared_tree_sha256,
        "isolation_receipt_sha256": "b".repeat(64),
        "unix_mcp_isolation_receipt_sha256": "c".repeat(64),
        "runtime": {
            "revision": UNIX_MCP_REVISION, "version": source.version, "target": target,
            "entry": "package/sigit", "args": ["--acp"], "files": files,
        }
    })
}

#[test]
fn sigit_linux_unix_mcp_approvals_are_per_gnu_target() {
    let source: CandidateSource = serde_json::from_str(UNIX_MCP_SOURCE).unwrap();
    let mut manifest: UnixMcpManifest = serde_json::from_str(UNIX_MCP_MANIFEST).unwrap();
    for target in [ARM, AMD] {
        assert!(unix_mcp_for(&source, &manifest, target).unwrap().is_none());
    }
    let arm = mcp_review(&source, ARM, "libraries/ld-linux-aarch64.so.1");
    let amd = mcp_review(&source, AMD, "libraries/ld-linux-x86-64.so.2");
    manifest.reviewed_runtimes.insert(ARM.into(), serde_json::from_value(arm).unwrap());
    assert!(unix_mcp_for(&source, &manifest, ARM).unwrap().is_some());
    assert!(unix_mcp_for(&source, &manifest, AMD).unwrap().is_none());
    manifest.reviewed_runtimes.insert(AMD.into(), serde_json::from_value(amd).unwrap());
    assert!(unix_mcp_for(&source, &manifest, AMD).unwrap().is_some());
    assert!(unix_mcp_for(&source, &manifest, "x86_64-unknown-linux-musl").unwrap().is_none());
}

#[test]
fn sigit_linux_unix_mcp_rejects_mismatched_release_entry_and_evidence() {
    let source: CandidateSource = serde_json::from_str(UNIX_MCP_SOURCE).unwrap();
    let mut manifest: UnixMcpManifest = serde_json::from_str(UNIX_MCP_MANIFEST).unwrap();
    let row = mcp_review(&source, ARM, "libraries/ld-linux-aarch64.so.1");
    let mut without_isolation = row.clone();
    without_isolation.as_object_mut().unwrap().remove("unix_mcp_isolation_receipt_sha256");
    assert!(serde_json::from_value::<UnixMcpApproval>(without_isolation).is_err());
    for (pointer, value) in [
        ("/prepared_tree_sha256", serde_json::json!("d".repeat(64))),
        ("/unix_mcp_isolation_receipt_sha256", serde_json::json!("b".repeat(64))),
        ("/unix_mcp_isolation_receipt_sha256", serde_json::json!("a".repeat(64))),
        ("/runtime/revision", serde_json::json!(READ_ONLY_REVISION)),
        ("/runtime/target", serde_json::json!(AMD)),
        ("/runtime/args", serde_json::json!(["--acp", "--extra"])),
        ("/runtime/entry", serde_json::json!("other/sigit")),
        ("/runtime/files/libraries~1ld-linux-aarch64.so.1/executable", serde_json::json!(false)),
        ("/runtime/files/build-receipt.json/sha256", serde_json::json!("0".repeat(64))),
    ] {
        let mut different = row.clone();
        *different.pointer_mut(pointer).unwrap() = value;
        manifest.reviewed_runtimes.insert(ARM.into(), serde_json::from_value(different).unwrap());
        assert!(unix_mcp_for(&source, &manifest, ARM).is_err(), "{pointer}");
    }
}
