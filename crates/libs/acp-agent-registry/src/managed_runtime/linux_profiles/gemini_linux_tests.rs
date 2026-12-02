use super::*;

#[test]
fn acp_linux_gemini_install_support_tracks_gnu_targets() {
    assert_eq!(PROFILE.install_supported(), Some(supports_target()));
    assert!(matches!(PROFILE, Profile::ReviewedLocal(profile) if profile.discover_host.is_none()));
}

#[test]
fn acp_linux_gemini_owned_entry_rejects_extra_flags_and_missing_artifacts() {
    let root = tempfile::tempdir().unwrap();
    let owned = root.path().join(REVISION).join("node_modules/.bin/gemini");
    assert!(
        verify_launch(root.path(), &owned, &[ACP_FLAG.into(), "--shiju-model-source".into()],)
            .unwrap_err()
            .contains("fixed ACP arguments")
    );
    assert!(verify_launch(root.path(), &owned, &[ACP_FLAG.into()]).is_err());
    assert!(verify_launch(root.path(), &root.path().join("custom/gemini"), &[]).is_ok());
}

#[test]
fn acp_linux_gemini_versioned_directory_rejects_symlink_and_incomplete_install() {
    let root = tempfile::tempdir().unwrap();
    let empty = tempfile::tempdir().unwrap();
    let destination = root.path().join(REVISION);
    assert!(discover(root.path()).unwrap().is_none());
    std::os::unix::fs::symlink(empty.path(), &destination).unwrap();
    assert!(discover(root.path()).unwrap_err().contains("directory"));
    std::fs::remove_file(&destination).unwrap();
    std::fs::create_dir(&destination).unwrap();
    assert!(discover(root.path()).unwrap_err().contains("missing"));
}
