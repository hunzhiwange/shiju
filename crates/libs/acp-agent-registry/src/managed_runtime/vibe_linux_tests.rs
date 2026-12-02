use super::*;
use std::os::unix::fs::symlink;

#[test]
fn acp_linux_vibe_profiles_only_review_fixed_gnu_artifacts_for_native_launch() {
    let manifest = LinuxManifest::load().unwrap();
    assert_eq!(manifest.revision, "vibe-3.0.4-model-source-v4");
    let x64 = manifest.target("x86_64").unwrap();
    let arm64 = manifest.target("aarch64").unwrap();
    assert_ne!(x64.files, arm64.files);
    assert!(manifest.target("riscv64").is_none());
    assert!(matches!(PROFILE, Profile::Reviewed(profile) if profile.discover_host.is_none()));
    assert_eq!(crate::builtin_agent_install_supported("vibe"), LINUX_GNU);
}

#[test]
fn acp_linux_vibe_rejects_stale_redirected_and_incomplete_owned_entries() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let manifest = LinuxManifest::load().unwrap();
    let runtime = root.join(&manifest.revision);
    let stale = root.join("vibe-3.0.4-model-source-v3/bin/vibe-acp");
    assert!(discover(root).unwrap().is_none());
    assert!(verify_launch(root, &stale, &[]).is_err());
    assert!(verify_launch(root, Path::new("/custom/vibe-acp"), &["--custom".into()]).is_ok());

    let other = tempfile::tempdir().unwrap();
    symlink(other.path(), &runtime).unwrap();
    assert!(discover(root).is_err());
    fs::remove_file(&runtime).unwrap();
    fs::create_dir(&runtime).unwrap();
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(discover(root).is_err());
}

#[test]
fn acp_linux_vibe_checks_artifact_digests_and_rejects_redirects() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let file = root.join("artifact");
    let alias = root.join("redirected");
    let expected = hex::encode(Sha256::digest(b"fixed"));
    fs::write(&file, b"fixed").unwrap();
    assert!(verify_file(&file, &expected).is_ok());
    symlink(&file, &alias).unwrap();
    assert!(verify_file(&alias, &expected).is_err());
    fs::write(&file, b"tampered").unwrap();
    assert!(verify_file(&file, &expected).is_err());
}
