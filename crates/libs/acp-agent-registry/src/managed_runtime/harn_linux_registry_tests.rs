use super::*;

#[test]
fn linux_harn_install_and_discovery_require_independent_native_review() {
    let manifest = manifest().unwrap();
    assert!(manifest.reviewed_engine_sha256.is_empty());
    assert!(manifest.reviewed_install_targets.is_empty());
    assert!(manifest.reviewed_prebuilt_files.is_empty());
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

#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
mod prebuilt {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use std::path::PathBuf;

    fn private(path: &Path) {
        fs::DirBuilder::new().mode(0o700).create(path).unwrap();
    }

    fn write_member(bundle: &Path, name: &str, bytes: &[u8], executable: bool) -> String {
        let path = bundle.join(name);
        fs::write(&path, bytes).unwrap();
        fs::set_permissions(
            &path,
            fs::Permissions::from_mode(if executable { 0o700 } else { 0o600 }),
        )
        .unwrap();
        hex::encode(Sha256::digest(bytes))
    }

    fn fixture_elf() -> [u8; 64] {
        let mut elf = [0u8; 64];
        elf[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        let machine: u16 = if cfg!(target_arch = "aarch64") { 183 } else { 62 };
        elf[18..20].copy_from_slice(&machine.to_le_bytes());
        elf
    }

    fn candidate(root: &Path) -> (Manifest, PathBuf) {
        let mut config = manifest().unwrap();
        let cache = root.join("candidates");
        private(&cache);
        let bundle = cache.join(&config.directory);
        private(&bundle);
        for (name, digest) in &mut config.files {
            *digest = write_member(&bundle, name, name.as_bytes(), name == "harn");
        }
        let pin = write_member(&bundle, "harn-native", &fixture_elf(), true);
        config.reviewed_engine_sha256.insert(target(), pin.clone());
        config.reviewed_install_targets.push(target());

        let mut receipt: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
        receipt["target"] = target().into();
        receipt["engine_sha256"] = pin.into();
        let metadata = REVIEWED_METADATA
            .into_iter()
            .map(|name| {
                let value = if name == "build-receipt.json" {
                    serde_json::to_vec(&receipt).unwrap()
                } else {
                    name.as_bytes().to_vec()
                };
                (name.to_string(), write_member(&bundle, name, &value, false))
            })
            .collect();
        config.reviewed_prebuilt_files.insert(target(), metadata);
        (config, bundle)
    }

    #[test]
    fn linux_harn_publishes_prebuilt_atomically_and_install_is_idempotent() {
        let root = tempfile::tempdir().unwrap();
        let (manifest, candidate) = candidate(root.path());
        let destination = root.path().join(&manifest.directory);
        assert!(!destination.exists());
        install_prebuilt(root.path(), &manifest).unwrap();
        assert!(!candidate.exists());
        let identity = runtime::linux_session_runtime::directory_id(&destination, true).unwrap();
        install_prebuilt(root.path(), &manifest).unwrap();
        assert_eq!(
            runtime::linux_session_runtime::directory_id(&destination, true).unwrap(),
            identity
        );
    }

    #[test]
    fn linux_harn_rejects_unreviewed_metadata_tampering_and_insecure_permissions() {
        let root = tempfile::tempdir().unwrap();
        let (mut manifest, candidate) = candidate(root.path());
        let reviewed = manifest.reviewed_prebuilt_files.remove(&target()).unwrap();
        assert!(install_prebuilt(root.path(), &manifest).is_err());
        manifest.reviewed_prebuilt_files.insert(target(), reviewed);

        let mut receipt: serde_json::Value =
            serde_json::from_slice(&fs::read(candidate.join("build-receipt.json")).unwrap())
                .unwrap();
        receipt["engine_sha256"] =
            write_member(&candidate, "harn-native", b"changed engine", true).into();
        let original = fs::read(candidate.join("build-receipt.json")).unwrap();
        write_member(
            &candidate,
            "build-receipt.json",
            &serde_json::to_vec(&receipt).unwrap(),
            false,
        );
        assert!(install_prebuilt(root.path(), &manifest).is_err());
        assert!(!root.path().join(&manifest.directory).exists());

        write_member(&candidate, "build-receipt.json", &original, false);
        write_member(&candidate, "harn-native", &fixture_elf(), true);
        let license = candidate.join("LICENSE-MIT");
        fs::set_permissions(&license, fs::Permissions::from_mode(0o664)).unwrap();
        assert!(install_prebuilt(root.path(), &manifest).is_err());
        fs::set_permissions(&license, fs::Permissions::from_mode(0o600)).unwrap();
        install_prebuilt(root.path(), &manifest).unwrap();
    }
}
