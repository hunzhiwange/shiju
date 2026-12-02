use super::*;

#[test]
fn acp_linux_codebuddy_installer_does_not_advertise_a_managed_host_entry() {
    assert_eq!(
        managed_runtime::linux_profile_install_support("codebuddy"),
        Some(supports_target())
    );
    assert!(managed_runtime::linux_native_only("codebuddy"));
}

#[test]
fn acp_linux_codebuddy_foreign_commands_keep_their_existing_launch_arguments() {
    let root = tempfile::tempdir().unwrap();
    let foreign = root.path().join("custom-codebuddy");
    assert!(verify_launch(root.path(), &foreign, &["custom".into()]).is_ok());
}

#[test]
fn acp_linux_codebuddy_owned_entry_requires_the_fixed_launcher_and_arguments() {
    let root = tempfile::tempdir().unwrap();
    let entry = root.path().join(REVISION).join("node_modules/@tencent-ai/codebuddy-code/bin/codebuddy");
    assert!(discover(root.path()).unwrap().is_none());
    assert!(verify_launch(root.path(), &entry, &["--acp".into()]).is_err());
    assert!(verify_launch(root.path(), &entry, &["--acp".into(), "--resume".into()]).is_err());
}

#[test]
fn acp_linux_codebuddy_redirection_of_a_reviewed_file_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    let payload = root.path().join("payload");
    fs::write(&payload, b"codebuddy test").unwrap();
    let digest = hex::encode(Sha256::digest(b"codebuddy test"));
    assert!(verify_file(&payload, &digest, false).is_ok());
    assert!(verify_file(&payload, &digest, true).is_err());
    let link = root.path().join("link");
    std::os::unix::fs::symlink(&payload, &link).unwrap();
    assert!(verify_file(&link, &digest, false).is_err());
}
