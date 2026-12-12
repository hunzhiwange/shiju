use super::super::*;
use super::super::SourceWorkspaceKind;
use super::{env_lock, test_config};
use tempfile::TempDir;

#[test]
fn default_source_prefers_home_env_when_available() {
    let _env_guard = env_lock();

    let target = TempDir::new().unwrap();

    let fake_home = target.path().join("fake-home");
    std::fs::create_dir_all(&fake_home).unwrap();

    let _home_guard = super::EnvGuard::set("HOME", Some(fake_home.to_str().unwrap()));

    let _userprofile_guard = super::EnvGuard::set("USERPROFILE", None);

    let config = test_config(target.path());

    let source = resolve_openclaw_workspace(&config, None);

    assert_eq!(source.kind, SourceWorkspaceKind::Default);

    assert_eq!(source.path, fake_home.join(".openclaw").join("workspace"));
}

#[test]
fn default_source_is_workspace_scoped_without_home_env() {
    let _env_guard = env_lock();

    let target = TempDir::new().unwrap();

    let _home_guard = super::EnvGuard::set("HOME", None);

    let _userprofile_guard = super::EnvGuard::set("USERPROFILE", None);

    let config = test_config(target.path());

    let source = resolve_openclaw_workspace(&config, None);

    assert_eq!(source.kind, SourceWorkspaceKind::Default);

    assert_eq!(source.path, target.path().join(".openclaw").join("workspace"));
}
