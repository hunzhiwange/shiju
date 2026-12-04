use super::*;

#[test]
fn sigit_linux_source_receipt_does_not_enable_install_or_discovery() {
    let manifest: Manifest = serde_json::from_str(MANIFEST).unwrap();
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        assert!(reviewed_for(&manifest, target).unwrap().is_none());
    }
    assert!(!supports_target());
    assert!(!unix_mcp_reviewed());
    assert!(!skill_snapshot_reviewed());
    let root = tempfile::tempdir().unwrap();
    for revision in [READ_ONLY_REVISION, UNIX_MCP_REVISION, SKILL_SNAPSHOT_REVISION] {
        let candidate = root.path().join(revision);
        std::fs::create_dir(&candidate).unwrap();
        std::fs::write(candidate.join("build-receipt.json"), r#"{"managed_launch":true}"#).unwrap();
    }
    assert!(discover(root.path()).unwrap().is_none());
    assert!(discover_unix_mcp(root.path()).unwrap().is_none());
    assert!(discover_skill_snapshot(root.path()).unwrap().is_none());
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

fn skill_review(
    source: &SkillSnapshotSource,
    base: &CandidateSource,
    target: &str,
) -> serde_json::Value {
    let mut runtime =
        mcp_review(base, target, loader_for_target(target).unwrap())["runtime"].clone();
    runtime["revision"] = serde_json::json!(source.revision);
    serde_json::json!({
        "prepared_tree_sha256": source.prepared_tree_sha256,
        "isolation_receipt_sha256": "d".repeat(64),
        "skill_snapshot_isolation_receipt_sha256": "e".repeat(64),
        "runtime": runtime,
    })
}

#[test]
fn sigit_linux_skill_snapshot_requires_the_fixed_source_and_exact_release() {
    let source: SkillSnapshotSource = serde_json::from_str(SKILL_SNAPSHOT_SOURCE).unwrap();
    let base: CandidateSource = serde_json::from_str(UNIX_MCP_SOURCE).unwrap();
    let manifest: SkillSnapshotManifest = serde_json::from_str(SKILL_SNAPSHOT_MANIFEST).unwrap();
    assert!(manifest.reviewed_runtimes.is_empty());
    for target in [ARM, AMD] {
        let row = skill_review(&source, &base, target);
        let approval = serde_json::from_value(row.clone()).unwrap();
        assert!(skill_snapshot_for(&source, &base, &approval, target).unwrap().is_some());
        assert!(
            skill_snapshot_for(&source, &base, &approval, "x86_64-unknown-linux-musl")
                .unwrap()
                .is_none()
        );
        let wrong_target = if target == ARM { AMD } else { ARM };
        assert!(skill_snapshot_for(&source, &base, &approval, wrong_target).is_err());
        for (pointer, value) in [
            ("/runtime/revision", serde_json::json!(UNIX_MCP_REVISION)),
            ("/runtime/revision", serde_json::json!(READ_ONLY_REVISION)),
            ("/prepared_tree_sha256", serde_json::json!(source.base_prepared_tree_sha256)),
            ("/skill_snapshot_isolation_receipt_sha256", serde_json::json!("d".repeat(64))),
            ("/skill_snapshot_isolation_receipt_sha256", serde_json::json!("a".repeat(64))),
            ("/runtime/args", serde_json::json!(["--acp", "--extra"])),
        ] {
            let mut invalid = row.clone();
            *invalid.pointer_mut(pointer).unwrap() = value;
            let invalid = serde_json::from_value(invalid).unwrap();
            assert!(skill_snapshot_for(&source, &base, &invalid, target).is_err(), "{pointer}");
        }
    }
    let approval = serde_json::from_value(skill_review(&source, &base, ARM)).unwrap();
    let mut unpinned: SkillSnapshotSource = serde_json::from_str(SKILL_SNAPSHOT_SOURCE).unwrap();
    unpinned.patch_sha256 = "f".repeat(64);
    assert!(skill_snapshot_for(&unpinned, &base, &approval, ARM).is_err());
    let mut wrong_base: SkillSnapshotSource = serde_json::from_str(SKILL_SNAPSHOT_SOURCE).unwrap();
    wrong_base.base_revision = READ_ONLY_REVISION.into();
    assert!(skill_snapshot_for(&wrong_base, &base, &approval, ARM).is_err());
}

#[test]
fn sigit_linux_skill_snapshot_rejects_reused_read_only_and_unix_mcp_receipts() {
    let source: SkillSnapshotSource = serde_json::from_str(SKILL_SNAPSHOT_SOURCE).unwrap();
    let base: CandidateSource = serde_json::from_str(UNIX_MCP_SOURCE).unwrap();
    let mut read_only: Manifest = serde_json::from_str(MANIFEST).unwrap();
    let mut unix_mcp: UnixMcpManifest = serde_json::from_str(UNIX_MCP_MANIFEST).unwrap();
    let mut approval: SkillSnapshotApproval =
        serde_json::from_value(skill_review(&source, &base, ARM)).unwrap();
    let mcp = mcp_review(&base, ARM, loader_for_target(ARM).unwrap());
    assert!(serde_json::from_value::<SkillSnapshotApproval>(mcp.clone()).is_err());
    unix_mcp.reviewed_runtimes.insert(ARM.into(), serde_json::from_value(mcp).unwrap());
    let mut read_only_runtime = approval.runtime.clone();
    read_only_runtime.revision = READ_ONLY_REVISION.into();
    read_only.reviewed_runtimes.insert(
        ARM.into(),
        Approval { runtime: read_only_runtime, isolation_receipt_sha256: "f".repeat(64) },
    );
    assert!(reject_reused_skill_evidence(&approval, &read_only, &unix_mcp).is_ok());
    for digest in ["b", "c", "f"] {
        approval.skill_snapshot_isolation_receipt_sha256 = digest.repeat(64);
        assert!(reject_reused_skill_evidence(&approval, &read_only, &unix_mcp).is_err());
    }
}

#[test]
fn sigit_linux_skill_build_receipt_binds_the_recipe_and_full_payload() {
    let source: SkillSnapshotSource = serde_json::from_str(SKILL_SNAPSHOT_SOURCE).unwrap();
    let base: CandidateSource = serde_json::from_str(UNIX_MCP_SOURCE).unwrap();
    let approval: SkillSnapshotApproval =
        serde_json::from_value(skill_review(&source, &base, ARM)).unwrap();
    let contract = approval.runtime;
    let mut files = serde_json::to_value(&contract.files).unwrap();
    files.as_object_mut().unwrap().remove("build-receipt.json");
    let receipt = serde_json::json!({
        "revision": SKILL_SNAPSHOT_REVISION, "version": base.version,
        "target": ARM, "prepared_tree_sha256": source.prepared_tree_sha256,
        "loader": "ld-linux-aarch64.so.1", "files": files,
    });
    assert!(verify_skill_snapshot_receipt(&source, &contract, &receipt).is_ok());
    let mut old = receipt.clone();
    old["prepared_tree_sha256"] = serde_json::json!(source.base_prepared_tree_sha256);
    assert!(verify_skill_snapshot_receipt(&source, &contract, &old).is_err());
    let mut partial = receipt;
    partial["files"].as_object_mut().unwrap().remove("LICENSE");
    assert!(verify_skill_snapshot_receipt(&source, &contract, &partial).is_err());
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
