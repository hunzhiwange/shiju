use super::windows_receipt_matches;

fn receipt() -> serde_json::Value {
    let source: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../../patches/acp-model-source/goose/windows-source.json"
    ))
    .unwrap();
    let architecture = if cfg!(target_arch = "x86_64") { "x64" } else { "arm64" };
    serde_json::json!({
        "version": source["version"],
        "source_sha256": source["source_sha256"],
        "patch_sha256": source["patch_sha256"],
        "lock_sha256": source["lock_sha256"],
        "target": source["targets"][architecture],
        "architecture": architecture,
    })
}

#[test]
fn windows_goose_skill_receipt_accepts_the_pinned_native_source_identity() {
    assert!(windows_receipt_matches(&receipt()));
}

#[test]
fn windows_goose_skill_receipt_rejects_old_patch_and_foreign_source_or_target() {
    for field in
        ["version", "source_sha256", "patch_sha256", "lock_sha256", "target", "architecture"]
    {
        let mut value = receipt();
        value[field] = "unreviewed".into();
        assert!(!windows_receipt_matches(&value), "accepted mismatched {field}");
        value.as_object_mut().unwrap().remove(field);
        assert!(!windows_receipt_matches(&value), "accepted missing {field}");
    }
}

#[test]
fn windows_goose_skill_receipt_does_not_promote_candidate_capabilities() {
    assert_eq!(acp_agent_registry::windows_acp_model_sources("goose"), (false, false));
    assert!(windows_receipt_matches(&receipt()));
}
