use super::recover_providers_for_home;
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

fn write_policy(path: &Path, contents: &[u8], mode: u32) {
    let directory = path.parent().unwrap();
    fs::create_dir_all(directory).unwrap();
    fs::set_permissions(directory, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(path, contents).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn invalid_local_policy_directory_does_not_block_startup() {
    let home = tempfile::tempdir().unwrap();
    let config = config_runtime_paths::home_config_dir(home.path());
    fs::create_dir_all(&config).unwrap();
    let root = config.join("local-apps");
    fs::write(&root, b"invalid").unwrap();
    recover_providers_for_home(home.path(), None).unwrap();
    assert_eq!(fs::read(root).unwrap(), b"invalid");
    assert!(!config_runtime_paths::global_database_path(home.path()).exists());
}

#[test]
fn stale_local_policies_do_not_block_other_tenants() {
    let home = tempfile::tempdir().unwrap();
    let root = config_runtime_paths::home_config_dir(home.path()).join("local-apps");
    let stale = root.join("old/access.json");
    write_policy(&stale, b"{", 0o600);
    let insecure = root.join("insecure/access.json");
    let valid = br#"{"principals":[],"hosts":[]}"#;
    write_policy(&insecure, valid, 0o644);
    recover_providers_for_home(home.path(), None).unwrap();
    let db = config_runtime_paths::global_database_path(home.path());
    assert!(!db.exists(), "rejected policies must not start imports");
    assert_eq!(fs::read(&stale).unwrap(), b"{");

    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    local_app_auth::initialize(home.path(), "p", "current").unwrap();
    recover_providers_for_home(home.path(), None).unwrap();
    assert!(db.exists(), "valid policy must still reach the import stage");
}

#[test]
fn explicit_policy_failure_never_falls_back_to_local_grants() {
    let home = tempfile::tempdir().unwrap();
    let root = config_runtime_paths::home_config_dir(home.path()).join("local-apps");
    let valid = br#"{"principals":[],"hosts":[]}"#;
    write_policy(&root.join("current/access.json"), valid, 0o600);
    let explicit = home.path().join("admin/access.json");
    write_policy(&explicit, valid, 0o644);
    assert!(recover_providers_for_home(home.path(), Some(&explicit)).is_err());
    assert!(!config_runtime_paths::global_database_path(home.path()).exists());
}
