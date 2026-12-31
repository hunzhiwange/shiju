use std::collections::HashMap;
use std::fs;

use serde_json::json;

use super::{all_from, get_from, remove_from, resolve_filepath, set_to, write_auth_file};
use auth_types::{ApiInfo, Info};

fn api_info(key: &str) -> Info {
    Info::Api(ApiInfo { key: key.to_string() })
}

fn assert_api_key(info: Option<Info>, expected: &str) {
    match info {
        Some(Info::Api(api)) => assert_eq!(api.key, expected),
        other => panic!("expected api info, got {other:?}"),
    }
}

#[test]
fn resolve_filepath_prefers_legacy_auth_file_when_present() {
    let temp = tempfile::tempdir().expect("temp dir should be created");
    let home = temp.path().join("home");
    let data = temp.path().join("data");
    let legacy = config_runtime_paths::home_config_dir(&home).join("auth.json");
    let primary = data.join("auth.json");

    fs::create_dir_all(legacy.parent().unwrap()).expect("legacy parent should be created");
    fs::create_dir_all(primary.parent().unwrap()).expect("primary parent should be created");
    fs::write(&legacy, "{}").expect("legacy file should be written");
    fs::write(&primary, "{}").expect("primary file should be written");

    assert_eq!(resolve_filepath(&home, &data), legacy);
}

#[test]
fn resolve_filepath_uses_primary_auth_file_when_legacy_missing() {
    let temp = tempfile::tempdir().expect("temp dir should be created");
    let home = temp.path().join("home");
    let data = temp.path().join("data");
    let primary = data.join("auth.json");

    fs::create_dir_all(primary.parent().unwrap()).expect("primary parent should be created");
    fs::write(&primary, "{}").expect("primary file should be written");

    assert_eq!(resolve_filepath(&home, &data), primary);
}

#[test]
fn resolve_filepath_falls_back_to_legacy_path_when_no_file_exists() {
    let temp = tempfile::tempdir().expect("temp dir should be created");
    let home = temp.path().join("home");
    let data = temp.path().join("data");

    assert_eq!(
        resolve_filepath(&home, &data),
        config_runtime_paths::home_config_dir(&home).join("auth.json")
    );
}

#[test]
fn all_from_returns_empty_for_unreadable_missing_or_invalid_content() {
    let temp = tempfile::tempdir().expect("temp dir should be created");
    let missing = temp.path().join("missing.json");
    let invalid_json = temp.path().join("invalid.json");
    let non_object = temp.path().join("non_object.json");

    fs::write(&invalid_json, "{").expect("invalid json should be written");
    fs::write(&non_object, "[]").expect("non object json should be written");

    assert!(all_from(&missing).is_empty());
    assert!(all_from(&invalid_json).is_empty());
    assert!(all_from(&non_object).is_empty());
}

#[test]
fn all_from_returns_empty_when_path_is_directory() {
    let temp = tempfile::tempdir().expect("temp dir should be created");
    let path = temp.path().join("auth.json");
    fs::create_dir_all(&path).expect("auth directory should be created");

    assert!(all_from(&path).is_empty());
}

#[test]
fn all_from_loads_api_keys_among_unsupported_and_malformed_entries() {
    let temp = tempfile::tempdir().expect("temp dir should be created");
    let path = temp.path().join("auth.json");

    let content = json!({
        "api": {
            "type": "api",
            "key": "api-key"
        },
        "oauth": {
            "type": "oauth",
            "refresh": "refresh-token",
            "access": "access-token",
            "expires": 42,
            "accountId": "account-1",
            "enterpriseUrl": null
        },
        "wellknown": {
            "type": "wellknown",
            "key": "wellknown-key",
            "token": "wellknown-token"
        },
        "bad": {
            "type": "api"
        }
    });
    fs::write(&path, content.to_string()).expect("auth file should be written");

    let data = all_from(&path);

    assert_eq!(data.len(), 1);
    assert_api_key(data.get("api").cloned(), "api-key");
}

#[test]
fn get_from_returns_matching_provider_only() {
    let temp = tempfile::tempdir().expect("temp dir should be created");
    let path = temp.path().join("auth.json");

    set_to(&path, "openai", &api_info("openai-key")).expect("auth should be written");

    assert_api_key(get_from(&path, "openai"), "openai-key");
    assert!(get_from(&path, "anthropic").is_none());
}

#[test]
fn set_to_creates_parent_directory_and_preserves_existing_entries() {
    let temp = tempfile::tempdir().expect("temp dir should be created");
    let path = temp.path().join("nested").join("auth.json");

    set_to(&path, "openai", &api_info("old-key")).expect("first auth should be written");
    set_to(&path, "anthropic", &api_info("anthropic-key")).expect("second auth should be written");
    set_to(&path, "openai", &api_info("new-key")).expect("auth should be overwritten");

    let data = all_from(&path);
    assert_eq!(data.len(), 2);
    assert_api_key(data.get("openai").cloned(), "new-key");
    assert_api_key(data.get("anthropic").cloned(), "anthropic-key");
}

#[test]
fn set_to_replaces_malformed_file_with_requested_entry() {
    let temp = tempfile::tempdir().expect("temp dir should be created");
    let path = temp.path().join("auth.json");
    fs::write(&path, "{").expect("malformed auth file should be written");

    set_to(&path, "openai", &api_info("replacement-key"))
        .expect("replacement auth should be written");

    let data = all_from(&path);
    assert_eq!(data.len(), 1);
    assert_api_key(data.get("openai").cloned(), "replacement-key");
}

#[test]
fn remove_from_deletes_matching_entry_and_keeps_others() {
    let temp = tempfile::tempdir().expect("temp dir should be created");
    let path = temp.path().join("auth.json");

    set_to(&path, "openai", &api_info("openai-key")).expect("openai auth should be written");
    set_to(&path, "anthropic", &api_info("anthropic-key"))
        .expect("anthropic auth should be written");

    remove_from(&path, "openai").expect("openai auth should be removed");
    remove_from(&path, "missing").expect("missing auth removal should still write");

    let data = all_from(&path);
    assert_eq!(data.len(), 1);
    assert!(!data.contains_key("openai"));
    assert_api_key(data.get("anthropic").cloned(), "anthropic-key");
}

#[test]
fn remove_from_missing_file_creates_empty_store() {
    let temp = tempfile::tempdir().expect("temp dir should be created");
    let path = temp.path().join("nested").join("auth.json");

    remove_from(&path, "missing").expect("empty auth store should be written");

    assert!(path.is_file());
    assert!(all_from(&path).is_empty());
    let value: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(&path).expect("empty auth store should be readable"),
    )
    .expect("empty auth store should contain valid json");
    assert_eq!(value, json!({}));
}

#[cfg(unix)]
#[test]
fn set_to_writes_auth_file_with_user_only_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().expect("temp dir should be created");
    let path = temp.path().join("auth.json");

    set_to(&path, "openai", &api_info("openai-key")).expect("auth should be written");

    let mode =
        fs::metadata(&path).expect("auth metadata should be readable").permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[cfg(unix)]
#[test]
fn set_to_restricts_permissions_on_existing_auth_file() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().expect("temp dir should be created");
    let path = temp.path().join("auth.json");
    fs::write(&path, "{}").expect("auth file should be written");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644))
        .expect("broad permissions should be set");

    set_to(&path, "openai", &api_info("openai-key")).expect("auth should be written");

    let mode =
        fs::metadata(&path).expect("auth metadata should be readable").permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn set_to_returns_error_when_parent_path_is_a_file() {
    let temp = tempfile::tempdir().expect("temp dir should be created");
    let parent_file = temp.path().join("not-a-directory");
    let path = parent_file.join("auth.json");
    fs::write(&parent_file, "").expect("parent file should be written");

    let err = set_to(&path, "openai", &api_info("openai-key")).expect_err("write should fail");

    assert!(
        matches!(err.kind(), std::io::ErrorKind::AlreadyExists | std::io::ErrorKind::NotADirectory),
        "unexpected error kind: {:?}",
        err.kind()
    );
}

#[test]
fn set_to_returns_error_when_auth_path_is_directory() {
    let temp = tempfile::tempdir().expect("temp dir should be created");
    let path = temp.path().join("auth.json");
    fs::create_dir_all(&path).expect("auth directory should be created");

    let err = set_to(&path, "openai", &api_info("openai-key")).expect_err("write should fail");

    assert_eq!(err.kind(), std::io::ErrorKind::IsADirectory);
}

#[test]
fn write_auth_file_returns_error_for_empty_path_without_parent() {
    let err = write_auth_file(std::path::Path::new(""), &HashMap::new())
        .expect_err("empty path write should fail");

    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn auth_file_cache_hits_when_unchanged_and_invalidates_on_modify_delete_and_writes() {
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    let temp = tempfile::tempdir().expect("temp dir should be created");
    let path = temp.path().join("auth.json");
    fs::write(&path, json!({"openai": {"type": "api", "key": "key-v1"}}).to_string())
        .expect("initial auth file should be written");

    let reads_before = super::DISK_READ_COUNT.load(Ordering::Relaxed);
    let first = super::all_from_arc(&path);
    let reads_after_first = super::DISK_READ_COUNT.load(Ordering::Relaxed);
    assert!(reads_after_first > reads_before);
    assert_api_key(first.get("openai").cloned(), "key-v1");

    // Repeated reads on unchanged file must hit cache without re-reading disk.
    let second = super::all_from_arc(&path);
    assert!(Arc::ptr_eq(&first, &second));
    assert_api_key(get_from(&path, "openai"), "key-v1");
    assert_eq!(
        super::DISK_READ_COUNT.load(Ordering::Relaxed),
        reads_after_first,
        "cache hit should avoid re-reading auth.json from disk"
    );

    // External modification must immediately reflect new content.
    fs::write(
        &path,
        json!({"openai": {"type": "api", "key": "key-external-v2"}, "anthropic": {"type": "api", "key": "anth-1"}})
            .to_string(),
    )
    .expect("updated auth file should be written");
    let third = super::all_from_arc(&path);
    assert!(!Arc::ptr_eq(&second, &third));
    assert_api_key(third.get("openai").cloned(), "key-external-v2");
    assert_api_key(get_from(&path, "anthropic"), "anth-1");

    // In-process set_to and remove_from must immediately invalidate cache.
    let rev_before = super::auth_revision();
    set_to(&path, "openai", &api_info("key-v3")).expect("set_to should succeed");
    assert!(super::auth_revision() > rev_before);
    assert_api_key(get_from(&path, "openai"), "key-v3");

    remove_from(&path, "anthropic").expect("remove_from should succeed");
    assert!(get_from(&path, "anthropic").is_none());
    assert_api_key(get_from(&path, "openai"), "key-v3");

    // External deletion must immediately reflect empty map.
    fs::remove_file(&path).expect("auth file should be removed");
    assert!(all_from(&path).is_empty());
    assert!(get_from(&path, "openai").is_none());
}
