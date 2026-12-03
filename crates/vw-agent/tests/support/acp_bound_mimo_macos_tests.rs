use super::*;

fn fixture(root: &Path) -> (Vec<u8>, Value) {
    let entry = root.join(ENTRY);
    fs::create_dir_all(entry.parent().unwrap()).unwrap();
    let binary = b"\xcf\xfa\xed\xfe\x0c\0\0\x01fixture";
    fs::write(&entry, binary).unwrap();
    let contract: Value = serde_json::from_str(CONTRACTS).unwrap();
    let mut receipt = contract["mimo-code"].clone();
    receipt["host"] = "aarch64-apple-darwin".into();
    receipt["lock_sha256"] = LOCK.into();
    receipt["sha256"] = hex::encode(Sha256::digest(binary)).into();
    write_receipt(root, &receipt);
    (include_bytes!("../fixtures/acp-model-connections/macos/mimo-code.json").to_vec(), receipt)
}

fn write_receipt(root: &Path, receipt: &Value) {
    fs::write(
        root.join(ENTRY).with_file_name("build-receipt.json"),
        serde_json::to_vec(receipt).unwrap(),
    )
    .unwrap();
}

#[test]
fn source_built_digest_keeps_scenarios_and_intel_contract() {
    let root = tempfile::tempdir().unwrap();
    let (bytes, receipt) = fixture(root.path());
    let mut expected: Value = serde_json::from_slice(&bytes).unwrap();
    let mut receipt = receipt;
    receipt["sha256"] = REBUILT_SHA256.into();
    let actual: Value =
        serde_json::from_slice(&bind_reviewed_card(&bytes, &receipt, REBUILT_SHA256).unwrap())
            .unwrap();
    expected["hosts"]["aarch64-apple-darwin"]["runtime"]["sha256"] = REBUILT_SHA256.into();
    assert_eq!(actual, expected);
}

#[test]
fn provenance_rejects_altered_inputs_before_accepting_digest() {
    for field in
        ["version", "source_sha256", "patch_sha256", "bun_sha256", "lock_sha256", "host", "sha256"]
    {
        let root = tempfile::tempdir().unwrap();
        let (bytes, mut receipt) = fixture(root.path());
        receipt["sha256"] = REBUILT_SHA256.into();
        receipt[field] = "wrong".into();
        write_receipt(root.path(), &receipt);
        assert!(
            bind_reviewed_card(&bytes, &receipt, REBUILT_SHA256).is_err(),
            "accepted altered {field}"
        );
    }
}

#[test]
fn native_architecture_and_artifact_tampering_are_rejected() {
    let root = tempfile::tempdir().unwrap();
    let (bytes, mut receipt) = fixture(root.path());
    fs::write(root.path().join(ENTRY), b"\xcf\xfa\xed\xfe\x07\0\0\x01intel").unwrap();
    assert!(prepare(&bytes, root.path()).is_err());
    receipt["sha256"] =
        hex::encode(Sha256::digest(fs::read(root.path().join(ENTRY)).unwrap())).into();
    write_receipt(root.path(), &receipt);
    assert!(prepare(&bytes, root.path()).unwrap_err().contains("native Darwin arm64"));
}

#[test]
fn source_built_receipt_cannot_replace_another_card_or_runtime() {
    for pointer in [
        "/key",
        "/platform",
        "/hosts/aarch64-apple-darwin/runtime/entry",
        "/hosts/aarch64-apple-darwin/runtime/version",
        "/hosts/aarch64-apple-darwin/runtime/discovery",
    ] {
        let root = tempfile::tempdir().unwrap();
        let (bytes, mut receipt) = fixture(root.path());
        receipt["sha256"] = REBUILT_SHA256.into();
        let mut card: Value = serde_json::from_slice(&bytes).unwrap();
        *card.pointer_mut(pointer).unwrap() = "wrong".into();
        assert!(
            bind_reviewed_card(&serde_json::to_vec(&card).unwrap(), &receipt, REBUILT_SHA256)
                .is_err()
        );
    }
}

#[test]
fn reviewed_executable_cannot_escape_private_staging() {
    let root = tempfile::tempdir().unwrap();
    let (bytes, _) = fixture(root.path());
    let outside = tempfile::tempdir().unwrap();
    let entry = root.path().join(ENTRY);
    fs::rename(&entry, outside.path().join("mimo")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("mimo"), entry).unwrap();
    assert!(prepare(&bytes, root.path()).unwrap_err().contains("escaped fixture HOME"));
}

#[test]
fn matching_forged_receipt_cannot_authorize_another_arm64_executable() {
    let root = tempfile::tempdir().unwrap();
    // Valid native header, exact source fields and a receipt matching the fake
    // executable: these claims must not replace the compiled-in trust root.
    let (bytes, receipt) = fixture(root.path());
    assert_eq!(
        receipt["sha256"],
        hex::encode(Sha256::digest(fs::read(root.path().join(ENTRY)).unwrap()))
    );
    assert!(prepare(&bytes, root.path()).unwrap_err().contains("independently reviewed"));
}

#[test]
fn historical_build_keeps_original_receipt_contract() {
    let card = include_bytes!("../fixtures/acp-model-connections/macos/mimo-code.json");
    let contracts: Value = serde_json::from_str(CONTRACTS).unwrap();
    let contract = &contracts["mimo-code"];
    let mut receipt = serde_json::json!({
        "version": contract["version"],
        "source_sha256": contract["source_sha256"],
        "patch_sha256": contract["patch_sha256"],
        "sha256": HISTORICAL_SHA256,
    });
    let actual: Value =
        serde_json::from_slice(&bind_reviewed_card(card, &receipt, HISTORICAL_SHA256).unwrap())
            .unwrap();
    assert_eq!(actual, serde_json::from_slice::<Value>(card).unwrap());
    receipt["host"] = "x86_64-apple-darwin".into();
    assert!(bind_reviewed_card(card, &receipt, HISTORICAL_SHA256).is_err());
    receipt.as_object_mut().unwrap().remove("host");
    receipt["sha256"] = REBUILT_SHA256.into();
    assert!(bind_reviewed_card(card, &receipt, REBUILT_SHA256).is_err());
}
