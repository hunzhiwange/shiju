use super::*;
use sha2::{Digest, Sha256};

#[test]
fn acp_linux_dimcode_manifest_matches_pinned_fallback_and_darwin_release() {
    let file: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
    let contract = managed_runtime::contract("dimcode").unwrap();
    let manifest = manifest().unwrap();
    assert_eq!(manifest.version, contract.version);
    assert_eq!(manifest.bin, contract.bin);
    assert_eq!(manifest.revision, format!("dimcode-{}-model-source-v3", manifest.version));
    let (_, args) = config_acp_install::acp_install_command("dimcode").unwrap();
    assert!(args.iter().any(|arg| *arg == "dimcode@0.5.28"));
    assert!(matches!(PROFILE, Profile::ReviewedLocal(profile) if profile.discover_host.is_none()));

    for (arch, package) in [("x86_64", "dimcode-linux-x64"), ("aarch64", "dimcode-linux-arm64")] {
        let target = &file["targets"][arch];
        assert_eq!(
            target["artifact_url"].as_str().unwrap(),
            format!("https://registry.npmjs.org/{package}/-/{package}-{}.tgz", manifest.version),
        );
        for key in ["archive_sha256", "source_sha256", "managed_sha256"] {
            assert_eq!(hex::decode(target[key].as_str().unwrap()).unwrap().len(), 32);
        }
        assert_ne!(target["source_sha256"], target["managed_sha256"]);
    }
    assert_ne!(
        manifest.targets["x86_64"].managed_sha256,
        manifest.targets["aarch64"].managed_sha256,
    );
}

#[test]
fn acp_linux_dimcode_verifier_rejects_bad_executable_architecture_and_links() {
    let root = tempfile::tempdir().unwrap();
    let mut manifest = manifest().unwrap();
    let directory = root.path().join(&manifest.revision);
    fs::create_dir(&directory).unwrap();
    let entry = directory.join(&manifest.bin);
    let bytes = b"local DimCode verification fixture";
    manifest.targets.get_mut("x86_64").unwrap().managed_sha256 = hex::encode(Sha256::digest(bytes));
    fs::write(&entry, bytes).unwrap();
    assert!(verified_entry(&directory, &manifest, "x86_64").is_err());
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(verified_entry(&directory, &manifest, "x86_64").unwrap(), entry);
    assert!(verified_entry(&directory, &manifest, "aarch64").is_err());
    assert!(verified_entry(&directory, &manifest, "riscv64").is_err());
    fs::write(&entry, b"corrupted").unwrap();
    assert!(verified_entry(&directory, &manifest, "x86_64").is_err());
    let external = root.path().join("redirected");
    fs::write(&external, bytes).unwrap();
    fs::set_permissions(&external, fs::Permissions::from_mode(0o700)).unwrap();
    fs::remove_file(&entry).unwrap();
    std::os::unix::fs::symlink(&external, &entry).unwrap();
    assert!(verified_entry(&directory, &manifest, "x86_64").is_err());
}

#[test]
fn acp_linux_dimcode_owned_launch_fails_closed_and_custom_command_is_preserved() {
    let root = tempfile::tempdir().unwrap();
    let manifest = manifest().unwrap();
    let entry = root.path().join(manifest.revision).join(manifest.bin);
    assert!(discover(root.path()).unwrap().is_none());
    assert!(verify_launch(root.path(), &entry, &["acp".into()]).is_err());
    assert!(verify_launch(root.path(), &entry, &["--version".into()]).is_err());
    assert!(verify_launch(root.path(), &root.path().join("custom/dim"), &["acp".into()]).is_ok());
}
