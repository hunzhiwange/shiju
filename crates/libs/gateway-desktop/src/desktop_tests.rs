use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use serde_json::{Value, json};
use tokio::sync::Mutex;

use super::*;
use agent_storage as storage;
use app_settings_store::settings_store::GatewaySettingsStore;
use agent_database::GlobalDatabase;
use vw_api_transport::id::TenantScope;

static DESKTOP_STORAGE_LOCK: Mutex<()> = Mutex::const_new(());

struct DesktopStorageSnapshot {
    json_tool_content: Option<ToolContentBody>,
    sql_tool_content: Option<ToolContentBody>,
    html_tool_content: Option<ToolContentBody>,
}

impl DesktopStorageSnapshot {
    async fn capture() -> Self {
        Self {
            json_tool_content: storage::read(&["desktop", "tool_content", "json"]).await.ok(),
            sql_tool_content: storage::read(&["desktop", "tool_content", "sql"]).await.ok(),
            html_tool_content: storage::read(&["desktop", "tool_content", "html"]).await.ok(),
        }
    }

    async fn restore(self) {
        restore_key(&["desktop", "tool_content", "json"], self.json_tool_content).await;
        restore_key(&["desktop", "tool_content", "sql"], self.sql_tool_content).await;
        restore_key(&["desktop", "tool_content", "html"], self.html_tool_content).await;
    }
}

async fn restore_key<T: serde::Serialize>(key: &[&str], value: Option<T>) {
    match value {
        Some(value) => storage::write(key, &value).await.expect("restore desktop storage key"),
        None => storage::remove(key).await.expect("remove desktop storage key"),
    }
}

async fn clear_desktop_storage() {
    storage::remove(&["desktop", "tool_content", "json"]).await.expect("clear json content");
    storage::remove(&["desktop", "tool_content", "sql"]).await.expect("clear sql content");
    storage::remove(&["desktop", "tool_content", "html"]).await.expect("clear html content");
}

#[test]
fn merge_preferences_patch_initializes_empty_preferences() {
    let mut current = Value::Null;

    merge_preferences_patch(
        &mut current,
        &json!({
            "model": "openai/gpt-5.1-codex-max",
            "compact": false
        }),
    );

    assert_eq!(
        current,
        json!({
            "model": "openai/gpt-5.1-codex-max",
            "compact": false
        })
    );
}

#[test]
fn merge_preferences_patch_null_removes_existing_key() {
    let mut current = json!({
        "model": "openai/gpt-5.1-codex-max",
        "compact": false
    });

    merge_preferences_patch(&mut current, &json!({ "model": null }));

    assert_eq!(current, json!({ "compact": false }));
}

#[test]
fn merge_preferences_patch_ignores_non_object_patch() {
    let mut current = json!({ "theme": "dark" });

    merge_preferences_patch(&mut current, &json!(["ignored"]));

    assert_eq!(current, json!({ "theme": "dark" }));
}

#[test]
fn merge_preferences_patch_replaces_nested_values_without_deep_merge() {
    let mut current = json!({
        "editor": {
            "font_size": 14,
            "word_wrap": true
        },
        "theme": "dark"
    });

    merge_preferences_patch(
        &mut current,
        &json!({
            "editor": {
                "font_size": 16
            }
        }),
    );

    assert_eq!(
        current,
        json!({
            "editor": {
                "font_size": 16
            },
            "theme": "dark"
        })
    );
}

#[test]
fn merge_preferences_patch_normalizes_scalar_current_before_ignoring_scalar_patch() {
    let mut current = json!("legacy-scalar");

    merge_preferences_patch(&mut current, &json!(false));

    assert_eq!(current, json!({}));
}

#[test]
fn service_command_normalization_allows_only_lifecycle_commands() {
    assert_eq!(normalize_service_command(" STATUS "), Some("status"));
    assert_eq!(normalize_service_command("install"), Some("install"));
    assert_eq!(normalize_service_command("start"), Some("start"));
    assert_eq!(normalize_service_command("stop"), Some("stop"));
    assert_eq!(normalize_service_command("restart"), Some("restart"));
    assert_eq!(normalize_service_command("uninstall"), Some("uninstall"));
    assert_eq!(normalize_service_command("daemon"), None);
    assert_eq!(normalize_service_command("../status"), None);
}

#[tokio::test]
async fn service_command_handler_rejects_unknown_command_before_loading_config() {
    let err = service_command_post(Path(ServiceCommandPath { command: "../../shell".to_string() }))
        .await
        .expect_err("unknown service command should fail");

    assert_eq!(err.status, StatusCode::BAD_REQUEST);
    assert_eq!(err.to_string(), "unsupported service command");
}

#[test]
fn service_command_response_round_trips_through_json() {
    let response =
        ServiceCommandResponse { command: "status".to_string(), output: "running".to_string() };

    let payload = serde_json::to_string(&response).expect("serialize service command response");
    let decoded: ServiceCommandResponse =
        serde_json::from_str(&payload).expect("deserialize service command response");

    assert_eq!(decoded, response);
}

#[test]
fn preferences_handlers_default_patch_and_persist_values() {
    let home = tempfile::tempdir().expect("temporary home");
    let database = GlobalDatabase::for_home(home.path()).expect("global database");
    let store = GatewaySettingsStore::new(database.clone()).expect("gateway settings store");
    let preferences_file = config_runtime_paths::home_config_dir(home.path())
        .join("storage/desktop/preferences.json");

    let tenant = TenantScope::default();
    let Json(defaults) =
        preferences_get_from_store(&store, &tenant).expect("preferences should load");
    assert_eq!(defaults, Value::Null);
    assert!(!preferences_file.exists());

    let Json(patched) = preferences_patch_in_store(
        &store,
        &tenant,
        Json(json!({
            "model": "openai/gpt-5.1-codex-max",
            "compact": false
        })),
    )
    .expect("preferences should patch");
    assert_eq!(patched["model"], "openai/gpt-5.1-codex-max");

    let Json(patched) = preferences_patch_in_store(
        &store,
        &tenant,
        Json(json!({
            "model": null,
            "temperature": 0.2
        })),
    )
    .expect("preferences should patch again");
    assert_eq!(patched, json!({ "compact": false, "temperature": 0.2 }));
    assert!(!preferences_file.exists());

    let reopened = GatewaySettingsStore::new(database).expect("reopen gateway settings store");
    let Json(stored) =
        preferences_get_from_store(&reopened, &tenant).expect("preferences should read back");
    assert_eq!(stored, patched);

    let legacy_home = tempfile::tempdir().expect("temporary legacy home");
    let legacy_store = GatewaySettingsStore::new(
        GlobalDatabase::for_home(legacy_home.path()).expect("legacy global database"),
    )
    .expect("legacy gateway settings store");
    let legacy_path = config_runtime_paths::home_config_dir(legacy_home.path())
        .join("storage/desktop/preferences.json");
    std::fs::create_dir_all(legacy_path.parent().expect("legacy parent"))
        .expect("create legacy directory");
    std::fs::write(&legacy_path, r#"{"theme":"legacy"}"#).expect("write legacy preferences");
    let Json(ignored) = preferences_get_from_store(&legacy_store, &tenant)
        .expect("legacy preferences should be ignored");
    assert_eq!(ignored, Value::Null);
    legacy_store
        .upsert(&tenant, "desktop.preferences", "default", r#"{"theme":"database"}"#)
        .expect("seed conflicting database value");

    let Json(conflict) =
        preferences_get_from_store(&legacy_store, &tenant).expect("database preference should win");
    assert_eq!(conflict, json!({ "theme": "database" }));
    assert_eq!(
        std::fs::read_to_string(&legacy_path).expect("legacy preferences remain"),
        r#"{"theme":"legacy"}"#
    );
}

#[test]
fn preferences_handlers_isolate_same_key_by_tenant_scope() {
    let home = tempfile::tempdir().expect("temporary home");
    let store =
        GatewaySettingsStore::new(GlobalDatabase::for_home(home.path()).expect("global database"))
            .expect("gateway settings store");
    let first = TenantScope::new("platform-a", "company-a").expect("first tenant");
    let second = TenantScope::new("platform-b", "company-b").expect("second tenant");

    let Json(_) = preferences_patch_in_store(&store, &first, Json(json!({"theme": "first"})))
        .expect("first preference");
    let Json(_) = preferences_patch_in_store(&store, &second, Json(json!({"theme": "second"})))
        .expect("second preference");

    let Json(first_value) =
        preferences_get_from_store(&store, &first).expect("first preference read");
    let Json(second_value) =
        preferences_get_from_store(&store, &second).expect("second preference read");
    assert_eq!(first_value, json!({"theme": "first"}));
    assert_eq!(second_value, json!({"theme": "second"}));
}

#[test]
fn preferences_get_reports_corrupt_stored_payload() {
    let home = tempfile::tempdir().expect("temporary home");
    let store =
        GatewaySettingsStore::new(GlobalDatabase::for_home(home.path()).expect("global database"))
            .expect("gateway settings store");
    let tenant = TenantScope::default();
    store
        .upsert(&tenant, DESKTOP_PREFERENCES_NAMESPACE, DEFAULT_CONFIG_KEY, "not-json")
        .expect("seed corrupt preferences");

    let err =
        preferences_get_from_store(&store, &tenant).expect_err("corrupt preferences should fail");

    assert_eq!(err.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(err.to_string().starts_with("invalid desktop preferences:"));
}

#[tokio::test]
async fn tool_content_handlers_validate_type_and_round_trip_content() {
    let _guard = DESKTOP_STORAGE_LOCK.lock().await;
    let snapshot = DesktopStorageSnapshot::capture().await;
    clear_desktop_storage().await;

    let Json(default_content) =
        tool_content_get(Path(ToolContentPath { tool_type: "json".to_string() }))
            .await
            .expect("default content should load");
    assert_eq!(default_content, json!({ "content": "" }));

    let Json(saved) = tool_content_put(
        Path(ToolContentPath { tool_type: "html".to_string() }),
        Json(ToolContentBody { content: "<main>Hi</main>".to_string() }),
    )
    .await
    .expect("content should save");
    assert_eq!(saved, json!({ "content": "<main>Hi</main>" }));

    let Json(read_back) = tool_content_get(Path(ToolContentPath { tool_type: "html".to_string() }))
        .await
        .expect("saved content should load");
    assert_eq!(read_back, saved);

    let Json(saved_sql) = tool_content_put(
        Path(ToolContentPath { tool_type: "sql".to_string() }),
        Json(ToolContentBody { content: "SELECT 1;".to_string() }),
    )
    .await
    .expect("sql content should save");
    let Json(read_sql) = tool_content_get(Path(ToolContentPath { tool_type: "sql".to_string() }))
        .await
        .expect("sql content should load");
    assert_eq!(read_sql, saved_sql);

    let err = tool_content_get(Path(ToolContentPath { tool_type: "yaml".to_string() }))
        .await
        .expect_err("unsupported get should fail");
    assert_eq!(err.status, StatusCode::BAD_REQUEST);
    assert_eq!(err.to_string(), "unsupported tool content type");

    let err = tool_content_put(
        Path(ToolContentPath { tool_type: "yaml".to_string() }),
        Json(ToolContentBody { content: "x".to_string() }),
    )
    .await
    .expect_err("unsupported put should fail");
    assert_eq!(err.status, StatusCode::BAD_REQUEST);

    let Json(sql_after_rejection) =
        tool_content_get(Path(ToolContentPath { tool_type: "sql".to_string() }))
            .await
            .expect("valid content should remain readable");
    assert_eq!(sql_after_rejection, json!({ "content": "SELECT 1;" }));

    snapshot.restore().await;
}

#[test]
fn project_preferences_handlers_report_missing_and_round_trip() {
    let project_path = "/tmp/vw project prefs/work.demo";
    let home = tempfile::tempdir().expect("temporary home");
    let database = GlobalDatabase::for_home(home.path()).expect("global database");
    let store = GatewaySettingsStore::new(database.clone()).expect("gateway settings store");
    let project_file = config_runtime_paths::home_config_dir(home.path())
        .join("storage/desktop/project_prefs/tmp_vw_project_prefs_work_demo.json");

    let tenant = TenantScope::default();
    let missing = project_preferences_get_from_store(
        &store,
        &tenant,
        Query(ProjectPreferencesQuery { project_path: project_path.to_string() }),
    )
    .expect_err("missing prefs should fail");
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert!(!project_file.exists());

    let body = ProjectPreferencesBody {
        model: "anthropic/claude-sonnet-4-5".to_string(),
        acp_agent: Some("codex".to_string()),
    };
    let Json(saved) = project_preferences_put_in_store(
        &store,
        &tenant,
        Query(ProjectPreferencesQuery { project_path: project_path.to_string() }),
        Json(body.clone()),
    )
    .expect("prefs should save");
    assert_eq!(saved.model, body.model);

    assert_eq!(saved.acp_agent, Some("codex".to_string()));

    let reopened = GatewaySettingsStore::new(database).expect("reopen gateway settings store");
    let Json(read_back) = project_preferences_get_from_store(
        &reopened,
        &tenant,
        Query(ProjectPreferencesQuery { project_path: project_path.to_string() }),
    )
    .expect("prefs should read back");
    assert_eq!(read_back.model, body.model);

    assert_eq!(read_back.acp_agent, Some("codex".to_string()));

    assert!(!project_file.exists());
    let stored = reopened
        .get(&tenant, "desktop.project_preferences", project_path)
        .expect("read exact project key")
        .expect("project preference row");
    assert_eq!(
        serde_json::from_str::<Value>(&stored).expect("stored project preferences"),
        serde_json::to_value(&body).expect("expected project preferences")
    );

    let legacy_home = tempfile::tempdir().expect("temporary legacy home");
    let legacy_store = GatewaySettingsStore::new(
        GlobalDatabase::for_home(legacy_home.path()).expect("legacy global database"),
    )
    .expect("legacy gateway settings store");
    let legacy_path = config_runtime_paths::home_config_dir(legacy_home.path())
        .join("storage/desktop/project_prefs/tmp_vw_project_prefs_work_demo.json");
    std::fs::create_dir_all(legacy_path.parent().expect("legacy parent"))
        .expect("create legacy project directory");
    std::fs::write(&legacy_path, r#"{"model":"legacy","acp_agent":null}"#)
        .expect("write legacy project preferences");
    let ignored = project_preferences_get_from_store(
        &legacy_store,
        &tenant,
        Query(ProjectPreferencesQuery { project_path: project_path.to_string() }),
    )
    .expect_err("legacy project preferences should be ignored");
    assert_eq!(ignored.status, StatusCode::NOT_FOUND);
    legacy_store
        .upsert(&tenant, "desktop.project_preferences", project_path, &stored)
        .expect("seed conflicting project database value");
    let Json(conflict) = project_preferences_get_from_store(
        &legacy_store,
        &tenant,
        Query(ProjectPreferencesQuery { project_path: project_path.to_string() }),
    )
    .expect("database project preferences should win");
    assert_eq!(conflict.model, body.model);
    assert_eq!(
        std::fs::read_to_string(&legacy_path).expect("legacy project preferences remain"),
        r#"{"model":"legacy","acp_agent":null}"#
    );

    let empty = project_preferences_get_from_store(
        &reopened,
        &tenant,
        Query(ProjectPreferencesQuery { project_path: "  ".to_string() }),
    )
    .expect_err("blank project path should fail");
    assert_eq!(empty.status, StatusCode::BAD_REQUEST);
}

#[test]
fn project_preferences_handlers_isolate_same_project_by_tenant_scope() {
    let home = tempfile::tempdir().expect("temporary home");
    let store =
        GatewaySettingsStore::new(GlobalDatabase::for_home(home.path()).expect("global database"))
            .expect("gateway settings store");
    let first = TenantScope::new("platform-a", "company-a").expect("first tenant");
    let second = TenantScope::new("platform-b", "company-b").expect("second tenant");
    let query = || Query(ProjectPreferencesQuery { project_path: "/shared/project".to_string() });

    let Json(_) = project_preferences_put_in_store(
        &store,
        &first,
        query(),
        Json(ProjectPreferencesBody {
            model: "first-model".to_string(),
            acp_agent: None,
        }),
    )
    .expect("first project preference");
    let Json(_) = project_preferences_put_in_store(
        &store,
        &second,
        query(),
        Json(ProjectPreferencesBody {
            model: "second-model".to_string(),
            acp_agent: Some("codex".to_string()),
        }),
    )
    .expect("second project preference");

    let Json(first_value) = project_preferences_get_from_store(&store, &first, query())
        .expect("first project preference read");
    let Json(second_value) = project_preferences_get_from_store(&store, &second, query())
        .expect("second project preference read");
    assert_eq!(first_value.model, "first-model");
    assert_eq!(second_value.model, "second-model");
}

#[test]
fn project_preferences_put_rejects_blank_path_without_persisting() {
    let home = tempfile::tempdir().expect("temporary home");
    let store =
        GatewaySettingsStore::new(GlobalDatabase::for_home(home.path()).expect("global database"))
            .expect("gateway settings store");
    let tenant = TenantScope::default();
    let blank_path = " \t ";

    let err = project_preferences_put_in_store(
        &store,
        &tenant,
        Query(ProjectPreferencesQuery { project_path: blank_path.to_string() }),
        Json(ProjectPreferencesBody {
            model: "unused".to_string(),
            acp_agent: None,
        }),
    )
    .expect_err("blank project path should fail");

    assert_eq!(err.status, StatusCode::BAD_REQUEST);
    assert_eq!(err.to_string(), "project path must not be empty");
    assert_eq!(
        store
            .list(&tenant, DESKTOP_PROJECT_PREFERENCES_NAMESPACE)
            .expect("check rejected project namespace"),
        Vec::new()
    );
}

#[test]
fn project_preferences_get_reports_corrupt_stored_payload() {
    let home = tempfile::tempdir().expect("temporary home");
    let store =
        GatewaySettingsStore::new(GlobalDatabase::for_home(home.path()).expect("global database"))
            .expect("gateway settings store");
    let tenant = TenantScope::default();
    let project_path = "/tmp/corrupt-project-preferences";
    store
        .upsert(&tenant, DESKTOP_PROJECT_PREFERENCES_NAMESPACE, project_path, r#"{"model":42}"#)
        .expect("seed corrupt project preferences");

    let err = project_preferences_get_from_store(
        &store,
        &tenant,
        Query(ProjectPreferencesQuery { project_path: project_path.to_string() }),
    )
    .expect_err("corrupt project preferences should fail");

    assert_eq!(err.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(err.to_string().starts_with("invalid desktop project preferences:"));
}

#[test]
fn project_preferences_json_defaults_and_omits_optional_agent() {
    let body: ProjectPreferencesBody = serde_json::from_value(json!({
        "model": "default-model"
    }))
    .expect("deserialize project preferences without agent");
    assert_eq!(body.acp_agent, None);

    let response = ProjectPreferencesResponse {
        model: body.model,
        acp_agent: body.acp_agent,
    };
    assert_eq!(
        serde_json::to_value(response).expect("serialize project preferences response"),
        json!({
            "model": "default-model"
        })
    );
}

#[tokio::test]
async fn external_apps_get_reports_platform_and_finder() {
    let Json(response) = external_apps_get(Query(ExternalAppsQuery::default()))
        .await
        .expect("external apps should load");

    assert_eq!(response.platform, host_platform());
    assert!(response.apps.iter().any(|app| app.id == "finder" && app.available));
    assert_eq!(detect_external_apps().first().map(|app| app.id.as_str()), Some("finder"));
}

#[cfg(unix)]
#[test]
fn unix_path_probe_detects_only_executable_files_without_subprocesses() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("temp dir");
    let exec_file = dir.path().join("fake-cursor");
    let non_exec_file = dir.path().join("plain-file");
    let subdir = dir.path().join("dir-entry");
    std::fs::write(&exec_file, "#!/bin/sh\nexit 0\n").expect("write fake executable");
    let mut perms = std::fs::metadata(&exec_file).expect("meta").permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&exec_file, perms).expect("chmod +x");
    std::fs::write(&non_exec_file, "not executable").expect("write plain file");
    let mut plain_perms = std::fs::metadata(&non_exec_file).expect("meta").permissions();
    plain_perms.set_mode(0o644);
    std::fs::set_permissions(&non_exec_file, plain_perms).expect("chmod 644");
    std::fs::create_dir(&subdir).expect("create subdir");

    let path_env = std::env::join_paths([dir.path()]).expect("join PATH");
    assert!(command_exists_in_unix_path("fake-cursor", Some(path_env.as_os_str())));
    assert!(!command_exists_in_unix_path("plain-file", Some(path_env.as_os_str())));
    assert!(!command_exists_in_unix_path("dir-entry", Some(path_env.as_os_str())));
    assert!(!command_exists_in_unix_path("missing-tool", Some(path_env.as_os_str())));
}

#[test]
fn windows_path_probe_respects_pathext_without_subprocesses() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("fake-code.cmd"), "@echo off\r\n").expect("write cmd");
    std::fs::write(dir.path().join("readme.txt"), "text").expect("write txt");

    let path_env = std::env::join_paths([dir.path()]).expect("join PATH");
    let pathext = std::ffi::OsStr::new(".EXE;.CMD;.BAT");
    assert!(command_exists_in_windows_path("fake-code", Some(path_env.as_os_str()), Some(pathext)));
    assert!(!command_exists_in_windows_path("readme", Some(path_env.as_os_str()), Some(pathext)));
    assert!(!command_exists_in_windows_path("missing", Some(path_env.as_os_str()), Some(pathext)));
}

#[tokio::test]
async fn external_apps_cache_reuses_within_ttl_and_bypasses_on_refresh() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let cache = std::sync::Mutex::new(None);
    let calls = Arc::new(AtomicUsize::new(0));
    let ttl = std::time::Duration::from_secs(60);

    let first = {
        let calls = Arc::clone(&calls);
        cached_external_apps_with(&cache, ttl, false, move || {
            let n = calls.fetch_add(1, Ordering::SeqCst) + 1;
            vec![ExternalAppState { id: format!("probe-{n}"), available: true }]
        })
        .await
        .expect("first probe")
    };
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(first[0].id, "probe-1");

    let second = {
        let calls = Arc::clone(&calls);
        cached_external_apps_with(&cache, ttl, false, move || {
            let n = calls.fetch_add(1, Ordering::SeqCst) + 1;
            vec![ExternalAppState { id: format!("probe-{n}"), available: true }]
        })
        .await
        .expect("cached probe")
    };
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(second[0].id, "probe-1");

    let refreshed = {
        let calls = Arc::clone(&calls);
        cached_external_apps_with(&cache, ttl, true, move || {
            let n = calls.fetch_add(1, Ordering::SeqCst) + 1;
            vec![ExternalAppState { id: format!("probe-{n}"), available: true }]
        })
        .await
        .expect("refreshed probe")
    };
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(refreshed[0].id, "probe-2");
}

#[tokio::test]
async fn external_open_handler_rejects_unknown_target_without_spawning() {
    let err = external_apps_open_post(Json(ExternalOpenRequest {
        path: "/tmp".to_string(),
        target: "definitely-unsupported".to_string(),
    }))
    .await
    .expect_err("unknown target should fail");

    assert_eq!(err.status, StatusCode::BAD_REQUEST);
    assert_eq!(err.to_string(), "unsupported external app target");
}

#[tokio::test]
async fn external_path_kind_uses_metadata_instead_of_extensions() {
    let root = tempfile::tempdir().expect("temp directory");
    let file = root.path().join("Makefile");
    let directory = root.path().join("project 100%.js");
    std::fs::write(&file, "all:").expect("write fixture");
    std::fs::create_dir(&directory).expect("create directory");

    for (path, expected) in [(file, FileNodeKind::File), (directory, FileNodeKind::Directory)] {
        let request = ExternalPathRequest { path: path.to_str().expect("UTF-8 path").to_owned() };
        let Json(kind) = external_path_kind_post(Json(request)).await.expect("classify path");
        assert_eq!(kind, expected);
    }
    let path = root.path().join("missing.php");
    let request = ExternalPathRequest { path: path.to_str().expect("UTF-8 path").to_owned() };
    let error = external_path_kind_post(Json(request)).await.expect_err("missing path must fail");
    assert_eq!(error.status, StatusCode::BAD_REQUEST);
}

#[test]
fn decode_file_url_path_decodes_plain_and_file_url_paths() {
    assert_eq!(decode_file_url_path("/tmp/space path"), "/tmp/space path");
    assert_eq!(decode_file_url_path("file:///tmp/space%20path"), "/tmp/space path");
    assert_eq!(decode_file_url_path("file://relative%2Fpath"), "relative/path");
}

#[test]
fn decode_file_url_path_preserves_invalid_percent_encoding() {
    assert_eq!(decode_file_url_path("plain%GGpath"), "plain%GGpath");
    #[cfg(not(windows))]
    {
        assert_eq!(decode_file_url_path("file:///tmp/%GG"), "/tmp/%GG");
        assert_eq!(decode_file_url_path("file:///"), "/");
    }
}

#[test]
fn validate_project_path_accepts_nonblank_and_rejects_whitespace() {
    assert!(super::validate_project_path("/tmp/project").is_ok());

    let error = super::validate_project_path(" \n\t ")
        .expect_err("whitespace-only project path should fail");
    assert_eq!(error.status, axum::http::StatusCode::BAD_REQUEST);
    assert_eq!(error.message, "project path must not be empty");
}

#[test]
fn router_can_be_constructed_for_unit_state() {
    let _router = router::<()>();
}

#[cfg(windows)]
#[tokio::test]
async fn acp_diagnostic_isolated_corust_uses_the_existing_request_limit() {
    let id = "x".repeat(129);
    let result = acp_diagnostic_request(
        Path(id.clone()),
        Json(AcpDiagnosticRequest::Builtin { builtin: "corust-agent".into() }),
    ).await;
    assert!(result.is_err());
    assert!(!acp_probes().lock().unwrap().contains_key(&id));
}

#[cfg(unix)]
#[tokio::test]
async fn acp_diagnostic_ignores_stale_results_gateway_probes_draft() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("probe.py");
    std::fs::write(&script, r#"
import sys,json,os
r=json.loads(sys.stdin.readline())
assert r['method']=='initialize'
assert sys.argv[1]=='argument with spaces'
assert os.environ['ACP_FIXTURE']=='draft value'
print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':{'protocolVersion':1,'agentCapabilities':{},'authMethods':[]}}),flush=True)
for line in sys.stdin:
    raise RuntimeError('unexpected request')
"#).unwrap();
    let config = acp_types::AcpAgentConfig {
        command: "python3".into(),
        args: vec![script.to_string_lossy().into_owned(), "argument with spaces".into()],
        env: [("ACP_FIXTURE".into(), "draft value".into())].into(),
    };
    let Json(result) =
        acp_diagnostic_post(Path("draft-fixture".into()), Json(config)).await.unwrap();
    assert_eq!(result, "connected");
    assert!(!acp_probes().lock().unwrap().contains_key("draft-fixture"));
}

#[cfg(unix)]
#[tokio::test]
async fn acp_diagnostic_ignores_stale_results_gateway_cancels_and_cleans_up() {
    let id = "cancel-fixture".to_string();
    let probe_id = id.clone();
    let probe = tokio::spawn(async move {
        acp_diagnostic_post(
            Path(probe_id),
            Json(acp_types::AcpAgentConfig {
                command: "python3".into(),
                args: vec!["-c".into(), "import time; time.sleep(30)".into()],
                env: Default::default(),
            }),
        )
        .await
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if acp_diagnostic_cancel(Path(id.clone())).await.0 {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(probe.await.unwrap().unwrap().0, "cancelled");
    assert!(!acp_probes().lock().unwrap().contains_key(&id));
}

#[test]
fn open_project_tabs_keep_order_and_empty_lists_per_user() {
    use gateway_desktop_settings::OPEN_PROJECT_TABS_PREF_KEY as TABS;
    use vw_api_transport::id::UserId;

    let home = tempfile::tempdir().unwrap();
    let store = GatewaySettingsStore::new(GlobalDatabase::for_home(home.path()).unwrap()).unwrap();
    let first = TenantScope::default().with_user_id(UserId::new("first").unwrap());
    let second = TenantScope::default().with_user_id(UserId::new("second").unwrap());
    let tabs = json!([
        "/repo/b", {"id": "apps"}, "/repo/a", {"id": "git_workbench"},
        {"id": "task_board", "project_path": "/repo/b"}
    ]);
    let _ = preferences_patch_in_store(&store, &first, Json(json!({(TABS): tabs}))).unwrap();
    assert!(preferences_get_from_store(&store, &second).unwrap().0.get(TABS).is_none());
    let _ = preferences_patch_in_store(&store, &second, Json(json!({(TABS): []}))).unwrap();
    assert_eq!(preferences_get_from_store(&store, &first).unwrap().0[TABS], tabs);
    assert_eq!(preferences_get_from_store(&store, &second).unwrap().0[TABS], json!([]));
}

#[test]
fn layout_is_personal_and_only_valid_with_the_matching_tab_list() {
    use gateway_desktop_settings::{OPEN_PROJECT_TABS_PREF_KEY as TABS, OPEN_TAB_LAYOUT_PREF_KEY as LAYOUT};
    use vw_api_transport::id::UserId;

    let home = tempfile::tempdir().unwrap();
    let store = GatewaySettingsStore::new(GlobalDatabase::for_home(home.path()).unwrap()).unwrap();
    let first = TenantScope::default().with_user_id(UserId::new("first").unwrap());
    let second = TenantScope::default().with_user_id(UserId::new("second").unwrap());
    let layout = json!({"selected": 0, "sessions": [[0, "session-a"]], "groups": []});
    let pair = json!({(TABS): ["/a"], (LAYOUT): layout});
    let _ = preferences_patch_in_store(&store, &first, Json(pair.clone())).unwrap();
    assert_eq!(preferences_get_from_store(&store, &first).unwrap().0[LAYOUT], layout);
    assert!(preferences_get_from_store(&store, &second).unwrap().0.get(LAYOUT).is_none());

    let mut current = pair;
    merge_preferences_patch(&mut current, &json!({(LAYOUT): {"selected": 1}}));
    assert_eq!(current[LAYOUT], layout);
    merge_preferences_patch(&mut current, &json!({(TABS): ["/b"]}));
    assert!(current.get(LAYOUT).is_none());
    merge_preferences_patch(&mut current, &json!({(TABS): [null, "/c"], (LAYOUT): layout}));
    assert_eq!(current[TABS], json!(["/c"]));
    assert!(current.get(LAYOUT).is_none());
}

#[test]
fn tab_aliases_preserve_valid_targets_and_strip_generated_titles() {
    use gateway_desktop_settings::OPEN_PROJECT_TABS_PREF_KEY as TABS;

    let mut current = json!({});
    merge_preferences_patch(
        &mut current,
        &json!({(TABS): [
            {"tab": "/repo/a", "alias": "  项目甲  "},
            {"tab": {"id": "apps", "title": "temporary"}, "alias": "Tools"},
            {"tab": {"id": "find:1"}, "alias": "Ignored"},
            {"tab": {"id": "knowledge"}, "alias": "bad\nname"},
            {"tab": {"resource": {"kind": "browser", "url": "https://example.org/help?q=private"},
                     "project_path": "/repo/a"}, "alias": "Docs"}
        ]}),
    );
    assert_eq!(
        current[TABS],
        json!([
            {"tab": "/repo/a", "alias": "项目甲"},
            {"tab": {"id": "apps"}, "alias": "Tools"},
            {"id": "knowledge"},
            {"tab": {"resource": {"kind": "browser", "url": "https://example.org/help"},
                     "project_path": "/repo/a"}, "alias": "Docs"}
        ])
    );
}

#[test]
fn main_tabs_store_only_navigation_fields_and_ignore_corrupt_replacements() {
    use gateway_desktop_settings::OPEN_PROJECT_TABS_PREF_KEY as TABS;

    let mut current = json!({});
    merge_preferences_patch(&mut current, &json!({(TABS): [
        "/repo/a", null, " ", {"id": "apps", "title": "temporary", "state": {}},
        {"id": "find:1"}, {"id": "task_board", "project_path": "bad\0path"},
        {"resource": {"kind": "file", "path": "../outside"}, "project_path": "/repo/a"},
        {"resource": {"kind": "terminal"}},
        {"resource": {"kind": "browser", "url": "https://example.org/help?q=private#anchor"},
         "project_path": "/repo/a"}
    ]}));
    let expected = json!([
        "/repo/a", {"id": "apps"},
        {"resource": {"kind": "browser", "url": "https://example.org/help"}, "project_path": "/repo/a"}
    ]);
    assert_eq!(current[TABS], expected);
    merge_preferences_patch(&mut current, &json!({(TABS): [false, {}]}));
    assert_eq!(current[TABS], expected);
    merge_preferences_patch(&mut current, &json!({(TABS): []}));
    assert_eq!(current[TABS], json!([]));
}

#[test]
fn resource_tabs_merge_by_project_and_only_store_personal_navigation_targets() {
    use gateway_desktop_settings::PROJECT_RESOURCE_TABS_PREF_KEY as TABS;
    use vw_api_transport::id::UserId;

    let home = tempfile::tempdir().unwrap();
    let store = GatewaySettingsStore::new(GlobalDatabase::for_home(home.path()).unwrap()).unwrap();
    let first = TenantScope::default().with_user_id(UserId::new("first").unwrap());
    let second = TenantScope::default().with_user_id(UserId::new("second").unwrap());
    let save = |tenant: &TenantScope, changes: Value| {
        preferences_patch_in_store(&store, tenant, Json(json!({(TABS): changes}))).unwrap().0
    };
    save(&first, json!({"/a": [
        {"kind":"new", "address":"draft"},
        {"kind":"browser", "url":"https://example.org/docs?q=private#section", "title":"private"},
        {"kind":"file", "path":"src/main.rs", "content":"draft"},
        {"kind":"file", "path":"../outside"},
        {"kind":"browser", "url":"https://user:pass@example.org/"},
        {"kind":"terminal", "command":"ignored"},
        {"kind":"terminal"}
    ]}));
    assert!(preferences_get_from_store(&store, &second).unwrap().0.get(TABS).is_none());
    save(&second, json!({"/a": [{"kind":"usage"}]}));
    save(&first, json!({"/b": [{"kind":"usage"}], "/a": [null, {"kind":"unknown"}]}));
    assert_eq!(preferences_get_from_store(&store, &first).unwrap().0[TABS], json!({
        "/a": [
            {"kind":"new"}, {"kind":"browser", "url":"https://example.org/docs"},
            {"kind":"file", "path":"src/main.rs"}, {"kind":"terminal"}, {"kind":"terminal"}
        ],
        "/b": [{"kind":"usage"}]
    }));
    assert_eq!(save(&first, json!({"/a": []}))[TABS], json!({"/b": [{"kind":"usage"}]}));
    assert!(save(&first, json!({"/b": []})).get(TABS).is_none());
    assert_eq!(preferences_get_from_store(&store, &second).unwrap().0[TABS],
        json!({"/a": [{"kind":"usage"}]}));
}

#[test]
fn task_composer_mode_preferences_are_isolated_by_authenticated_user() {
    use gateway_desktop_settings::{
        TASK_DETAIL_COMMENT_ONLY_PREF_KEY as COMMENT_ONLY, TASK_DETAIL_REPLY_AGENT_PREF_KEY as AGENT,
        TASK_DETAIL_REPLY_MODEL_PREF_KEY as MODEL,
        WORKBENCH_AGENT_LAUNCH_PREF_KEY as WORKBENCH_LAUNCH,
    };
    use vw_api_transport::id::UserId;

    let home = tempfile::tempdir().unwrap();
    let store = GatewaySettingsStore::new(GlobalDatabase::for_home(home.path()).unwrap()).unwrap();
    let first = TenantScope::default().with_user_id(UserId::new("first").unwrap());
    let second = TenantScope::default().with_user_id(UserId::new("second").unwrap());
    let create = "task_board_create_composer_mode";
    let reply = "task_board_reply_composer_mode";
    let selected_model = json!({
        "agent": "profile:worker",
        "selection": {"model": "fixture/model"},
    });
    let workbench_launch = json!({
        "default": {"mode": "client_acp", "client_model": {"model": "deepseek/deepseek-flash"}},
        "agents": {"acp-codex": {"mode": "tui"}},
    });

    let Json(_) = preferences_patch_in_store(
        &store,
        &first,
        Json(json!({
            "theme": "dark", (create): "advanced", (COMMENT_ONLY): true,
            (AGENT): "profile:worker", (MODEL): selected_model,
            (WORKBENCH_LAUNCH): workbench_launch,
        })),
    )
    .unwrap();
    let Json(_) = preferences_patch_in_store(&store, &second, Json(json!({(reply): "advanced"}))).unwrap();
    let Json(_) = preferences_patch_in_store(
        &store,
        &first,
        Json(json!({
            (create): "simple",
            (COMPOSER_MODES_BY_USER): {"second": {(reply): "simple"}},
        })),
    )
    .unwrap();

    let Json(first_value) = preferences_get_from_store(&store, &first).unwrap();
    let Json(second_value) = preferences_get_from_store(&store, &second).unwrap();
    assert_eq!(
        first_value,
        json!({
            "theme": "dark", (create): "simple", (COMMENT_ONLY): true,
            (AGENT): "profile:worker", (MODEL): selected_model,
            (WORKBENCH_LAUNCH): workbench_launch,
        })
    );
    assert_eq!(second_value, json!({"theme": "dark", (reply): "advanced"}));
    let Json(_) = preferences_patch_in_store(
        &store,
        &first,
        Json(json!({(create): null, (AGENT): null, (MODEL): null, (WORKBENCH_LAUNCH): null})),
    )
    .unwrap();
    assert_eq!(
        preferences_get_from_store(&store, &first).unwrap().0,
        json!({"theme": "dark", (COMMENT_ONLY): true})
    );
    assert_eq!(preferences_get_from_store(&store, &second).unwrap().0, second_value);
}
