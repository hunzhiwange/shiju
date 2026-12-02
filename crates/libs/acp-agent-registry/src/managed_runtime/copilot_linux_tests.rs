use super::*;
use std::os::unix::fs::symlink;

#[test]
fn acp_linux_copilot_has_two_pinned_gnu_packages() {
    let artifacts = manifest().unwrap();
    assert_eq!(artifacts.version, "1.0.105");
    assert_eq!(artifacts.targets.len(), 2);
    for (arch, suffix) in [("x86_64", "x64"), ("aarch64", "arm64")] {
        let target = &artifacts.targets[arch];
        assert_eq!(target.package, format!("@github/copilot-linux-{suffix}"));
        assert_eq!(target.sea_sha256.len(), 64);
        assert!(
            target
                .files
                .contains_key(&format!("embedded/prebuilds/linux-{suffix}/copilot-runtime"))
        );
    }
    assert!(PROFILE.discover_host.is_none());
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_copilot_missing_or_redirected_runtime_does_not_fall_back() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join(manifest().unwrap().revision);
    let command = directory.join(ALIAS);
    let args = ARGS.map(String::from);
    assert!(discover(root.path()).unwrap().is_none());
    assert!(verify_launch(root.path(), &root.path().join("custom/copilot"), &[]).is_ok());
    assert!(verify_launch(root.path(), &command, &args[..2]).is_err());
    assert!(verify_launch(root.path(), &command, &args).is_err());

    let external = tempfile::tempdir().unwrap();
    symlink(external.path(), &directory).unwrap();
    assert!(discover(root.path()).is_err());
    assert!(verify_launch(root.path(), &command, &args).is_err());
}

#[test]
fn acp_linux_copilot_rejects_payload_tampering_and_redirects() {
    let root = tempfile::tempdir().unwrap();
    let artifact = root.path().canonicalize().unwrap().join("copilot");
    let expected = hex::encode(Sha256::digest(b"reviewed"));
    fs::write(&artifact, b"reviewed").unwrap();
    fs::set_permissions(&artifact, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(verify_file(&artifact, &expected, true).is_ok());

    fs::write(&artifact, b"changed").unwrap();
    assert!(verify_file(&artifact, &expected, true).is_err());
    fs::write(&artifact, b"reviewed").unwrap();
    let redirected = artifact.with_extension("link");
    symlink(&artifact, &redirected).unwrap();
    assert!(verify_file(&redirected, &expected, true).is_err());
}
