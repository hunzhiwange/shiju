use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

#[test]
fn acp_linux_autohand_installs_only_as_a_native_profile() {
    let Profile::ReviewedLocal(profile) = PROFILE else {
        panic!("AutoHand must use its native-only reviewed installation path");
    };
    assert!(profile.discover_host.is_none());
    let artifact = artifact().unwrap();
    assert_eq!(&artifact.bin, "dist/index.js");
    assert_eq!(hex::encode(Sha256::digest(LOCK.as_bytes())), artifact.lock_sha256);
    for file in ["dist/shiju-session-boundary.mjs", "dist/shiju-linux-mcp-boundary.mjs"] {
        assert!(artifact.files.contains_key(file), "missing {file} from digest contract");
    }
}

#[test]
fn acp_linux_autohand_rejects_changed_and_redirected_artifacts() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let source = root.join("sample.js");
    let digest = hex::encode(Sha256::digest(b"fixture"));
    fs::write(&source, b"fixture").unwrap();
    assert!(verify_file(&source, &digest).is_ok());

    let alias = root.join("alias.js");
    symlink(&source, &alias).unwrap();
    assert!(verify_file(&alias, &digest).is_err());
    fs::remove_file(&alias).unwrap();
    fs::hard_link(&source, &alias).unwrap();
    assert!(verify_file(&source, &digest).is_err());
    fs::remove_file(alias).unwrap();
    fs::write(&source, b"changed").unwrap();
    assert!(verify_file(&source, &digest).is_err());
}

#[test]
fn acp_linux_autohand_rejects_unverified_owned_entries_but_allows_external_commands() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let args = ["--acp".into()];
    let other = if std::env::consts::ARCH == "aarch64" { "x86_64" } else { "aarch64" };
    assert!(verify_launch(&root, &root.join(runtime_name(other)).join(SHIM), &args).is_err());
    assert!(
        verify_launch(&root, &root.join("autohand-0.9.11-model-source-v1").join(SHIM), &args)
            .is_err()
    );
    assert!(verify_launch(&root, &root.join("custom/autohand"), &args).is_ok());
    if supports_target() {
        let runtime = root.join(runtime_name(std::env::consts::ARCH));
        fs::create_dir(&runtime).unwrap();
        fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(
            discover(&root).is_err(),
            "an incomplete runtime must not fall back to a different CLI"
        );
    }
}

#[test]
fn acp_linux_autohand_accepts_only_the_reviewed_native_argument_lists() {
    let pair =
        ["--acp", "--set", "features.codeMode=false", "--set", "ui.completionReportEnabled=false"]
            .map(String::from);
    assert!(reviewed_args(&pair[..1]));
    assert!(reviewed_args(&pair));
    assert!(!reviewed_args(&pair[..3]));
    let mut reversed = pair;
    reversed.swap(2, 4);
    assert!(!reviewed_args(&reversed));
}
