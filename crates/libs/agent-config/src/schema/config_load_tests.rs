use super::config_load::{
    config_json_path, is_retired_agent_tool_policy, load_config_for_tenant_from_store,
    load_config_from_json_root, load_config_from_toml_path,
};
use super::workspace::ConfigResolutionSource;
use crate::store::SystemConfigStore;
use agent_database::GlobalDatabase;
use serde_json::json;
use vw_api_transport::id::TenantScope;

#[test]
fn config_json_path_appends_stable_filename() {
    assert_eq!(
        config_json_path(std::path::Path::new("/tmp/vw")),
        std::path::Path::new("/tmp/vw/shiju.json")
    );
}

#[test]
fn retired_agent_tool_policy_matches_only_removed_nested_key() {
    assert!(is_retired_agent_tool_policy("agents.main.tool_policy"));
    assert!(!is_retired_agent_tool_policy("agents.tool_policy"));
    assert!(!is_retired_agent_tool_policy("agents.main.model"));
    assert!(!is_retired_agent_tool_policy("tools.main.tool_policy"));
}

#[test]
fn saved_retired_acp_bindings_do_not_prevent_config_load() {
    let temp = tempfile::tempdir().unwrap();
    let config = crate::schema::config_load::decode_json_config_with_environment(
        json!({
            "agents": {
                "acp-devin": {
                    "builtin": true, "provider": "", "model": "",
                    "runtime": {"kind": "acp", "backend": "devin"}
                },
                "custom-retired": {
                    "provider": "", "model": "",
                    "runtime": {"kind": "acp", "backend": "devin"}
                },
                "custom-codex": {
                    "provider": "", "model": "",
                    "runtime": {"kind": "acp", "backend": "codex"}
                }
            },
            "acp": {"devin": {"command": "devin"}, "codex": {"command": "codex-acp"}}
        }),
        &config_json_path(temp.path()),
        temp.path().to_path_buf(),
        temp.path(),
        |_| {},
    )
    .unwrap();

    assert!(!config.agents.contains_key("acp-devin"));
    assert!(!config.agents.contains_key("custom-retired"));
    assert!(config.agents.contains_key("custom-codex"));
    assert!(!config.acp.contains_key("devin"));
    assert_eq!(config.acp["codex"].command, "codex-acp");
}

#[tokio::test]
async fn load_config_from_json_root_returns_none_for_missing_or_empty_file() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("vibewindow.json");

    let loaded = load_config_from_json_root(
        &path,
        tmp.path().join("workspace"),
        tmp.path(),
        ConfigResolutionSource::DefaultConfigDir,
    )
    .await
    .unwrap();

    assert!(loaded.is_none());
}

#[tokio::test]
async fn load_config_from_json_root_treats_non_object_root_as_absent() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("vibewindow.json");
    tokio::fs::write(&path, "[]").await.unwrap();

    let loaded = load_config_from_json_root(
        &path,
        tmp.path().join("workspace"),
        tmp.path(),
        ConfigResolutionSource::DefaultConfigDir,
    )
    .await
    .unwrap();

    assert!(loaded.is_none());
}

#[tokio::test]
async fn load_config_from_json_root_reports_parse_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("vibewindow.json");
    tokio::fs::write(&path, "{").await.unwrap();

    let error = load_config_from_json_root(
        &path,
        tmp.path().join("workspace"),
        tmp.path(),
        ConfigResolutionSource::DefaultConfigDir,
    )
    .await
    .unwrap_err();

    assert!(error.to_string().contains("Failed to parse config file"));
}

#[tokio::test]
async fn load_config_from_json_root_propagates_deserialize_secret_and_validation_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("vibewindow.json");

    for (contents, expected_error) in [
        (r#"{"default_temperature":"warm"}"#, "Failed to deserialize config payload"),
        (
            r#"{"default_temperature":0.7,"api_key":"enc2:not-hex"}"#,
            "Failed to decrypt config.api_key",
        ),
        (r#"{"default_temperature":0.7,"gateway":{"host":""}}"#, "gateway.host must not be empty"),
    ] {
        tokio::fs::write(&path, contents).await.unwrap();

        let error = load_config_from_json_root(
            &path,
            tmp.path().join("workspace"),
            tmp.path(),
            ConfigResolutionSource::DefaultConfigDir,
        )
        .await
        .unwrap_err();

        assert!(error.to_string().contains(expected_error), "unexpected error: {error:#}");
    }
}

#[tokio::test]
async fn load_config_from_toml_path_sets_runtime_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("legacy.toml");
    tokio::fs::write(&path, "default_model = \"model\"\ndefault_temperature = 0.7\n")
        .await
        .unwrap();
    let workspace = tmp.path().join("workspace");

    let loaded = load_config_from_toml_path(
        &path,
        workspace.clone(),
        tmp.path(),
        ConfigResolutionSource::DefaultConfigDir,
    )
    .await
    .unwrap();

    assert_eq!(loaded.config_path, path);
    assert_eq!(loaded.workspace_dir, workspace);
    assert_eq!(loaded.default_model.as_deref(), Some("model"));
}

#[tokio::test]
async fn load_config_from_toml_path_normalizes_legacy_gateway_table() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("legacy.toml");
    tokio::fs::write(&path, "default_temperature = 0.7\n[Gateway]\nauth_enabled = true\n")
        .await
        .unwrap();

    let loaded = load_config_from_toml_path(
        &path,
        tmp.path().join("workspace"),
        tmp.path(),
        ConfigResolutionSource::DefaultConfigDir,
    )
    .await
    .unwrap();

    assert!(loaded.gateway.auth_enabled);
}

#[tokio::test]
async fn load_config_from_toml_path_reports_read_and_parse_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("legacy.toml");

    let read_error = load_config_from_toml_path(
        &path,
        tmp.path().join("workspace"),
        tmp.path(),
        ConfigResolutionSource::DefaultConfigDir,
    )
    .await
    .unwrap_err();
    assert!(read_error.to_string().contains("Failed to read config file"));

    tokio::fs::write(&path, "default_temperature = [").await.unwrap();
    let parse_error = load_config_from_toml_path(
        &path,
        tmp.path().join("workspace"),
        tmp.path(),
        ConfigResolutionSource::DefaultConfigDir,
    )
    .await
    .unwrap_err();
    assert!(parse_error.to_string().contains("Failed to parse config file"));
}

#[tokio::test]
async fn load_config_from_toml_path_propagates_deserialize_secret_and_validation_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("legacy.toml");

    for (contents, expected_error) in [
        ("default_temperature = \"warm\"\n", "Failed to deserialize config file"),
        (
            "default_temperature = 0.7\napi_key = \"enc2:not-hex\"\n",
            "Failed to decrypt config.api_key",
        ),
        ("default_temperature = 0.7\n[gateway]\nhost = \"\"\n", "gateway.host must not be empty"),
    ] {
        tokio::fs::write(&path, contents).await.unwrap();

        let error = load_config_from_toml_path(
            &path,
            tmp.path().join("workspace"),
            tmp.path(),
            ConfigResolutionSource::DefaultConfigDir,
        )
        .await
        .unwrap_err();

        assert!(error.to_string().contains(expected_error), "unexpected error: {error:#}");
    }
}

#[tokio::test]
async fn load_config_merges_tenant_base_project_override_then_environment() {
    let temp_home = tempfile::tempdir().unwrap();
    let config_dir = temp_home.path().join("config");
    let project_dir = temp_home.path().join("project");
    tokio::fs::create_dir_all(&config_dir).await.unwrap();
    tokio::fs::create_dir_all(&project_dir).await.unwrap();

    let store = SystemConfigStore::new(
        GlobalDatabase::new(temp_home.path().join("database/_index.sqlite3")).unwrap(),
    )
    .unwrap();
    let tenant = TenantScope::new("platform-a", "company-a").unwrap();
    let other_tenant = TenantScope::new("platform-a", "company-b").unwrap();
    store
        .upsert(
            &tenant,
            &json!({
                "default_model": "database-model",
                "default_provider": "database-provider",
                "default_temperature": 0.2
            })
            .to_string(),
        )
        .unwrap();
    store
        .upsert(
            &other_tenant,
            &json!({
                "default_model": "other-model",
                "default_provider": "other-provider",
                "default_temperature": 0.9
            })
            .to_string(),
        )
        .unwrap();

    let override_contents = json!({
        "default_provider": "project-provider",
        "default_model": "project-model"
    })
    .to_string();
    store.upsert_project(&tenant, project_dir.to_str().unwrap(), &override_contents).unwrap();

    let loaded = load_config_for_tenant_from_store(
        &store,
        &tenant,
        Some(&project_dir),
        &config_dir,
        project_dir.clone(),
        ConfigResolutionSource::DefaultConfigDir,
        |config| config.default_model = Some("environment-model".to_string()),
    )
    .await
    .unwrap();

    assert_eq!(loaded.default_temperature, 0.2, "database base must be retained");
    assert_eq!(loaded.default_provider.as_deref(), Some("project-provider"));
    assert_eq!(loaded.default_model.as_deref(), Some("environment-model"));
    assert_eq!(loaded.workspace_dir, project_dir);
    assert_eq!(loaded.config_path, config_dir.join("shiju.json"));
    assert!(!project_dir.join(".vibewindow.json").exists());

    let other_loaded = load_config_for_tenant_from_store(
        &store,
        &other_tenant,
        None,
        &config_dir,
        config_dir.join("workspace"),
        ConfigResolutionSource::DefaultConfigDir,
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(other_loaded.default_model.as_deref(), Some("other-model"));
    assert_eq!(other_loaded.default_provider.as_deref(), Some("other-provider"));
    assert_eq!(other_loaded.default_temperature, 0.9);

    let clean_project = temp_home.path().join("nested/clean-project");
    tokio::fs::create_dir_all(&clean_project).await.unwrap();
    tokio::fs::write(
        clean_project.join(".vibewindow.json"),
        r#"{"default_provider":"must-not-be-scanned"}"#,
    )
    .await
    .unwrap();
    let clean_project_loaded = load_config_for_tenant_from_store(
        &store,
        &tenant,
        Some(&clean_project),
        &config_dir,
        clean_project.clone(),
        ConfigResolutionSource::DefaultConfigDir,
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(clean_project_loaded.default_model.as_deref(), Some("database-model"));
    assert_eq!(clean_project_loaded.default_provider.as_deref(), Some("database-provider"));
    assert!(clean_project.join(".vibewindow.json").exists());

    let new_tenant = TenantScope::new("platform-b", "company-new").unwrap();
    let initialized = load_config_for_tenant_from_store(
        &store,
        &new_tenant,
        None,
        &config_dir,
        config_dir.join("workspace"),
        ConfigResolutionSource::DefaultConfigDir,
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(initialized.default_provider.as_deref(), Some("shiju"));
    let initialized_payload: serde_json::Value =
        serde_json::from_str(&store.get(&new_tenant).unwrap().unwrap()).unwrap();
    assert!(initialized_payload.is_object());
    assert!(initialized_payload.get("gateway").is_some());
}

#[tokio::test]
async fn load_config_from_store_normalizes_legacy_model_aliases_without_overriding_current_keys() {
    let temp_home = tempfile::tempdir().unwrap();
    let config_dir = temp_home.path().join("config");
    tokio::fs::create_dir_all(&config_dir).await.unwrap();
    let store = SystemConfigStore::new(
        GlobalDatabase::new(temp_home.path().join("database/_index.sqlite3")).unwrap(),
    )
    .unwrap();
    let legacy_tenant = TenantScope::new("platform", "legacy-company").unwrap();
    let conflict_tenant = TenantScope::new("platform", "conflict-company").unwrap();
    store
        .upsert(
            &legacy_tenant,
            &json!({
                "model": "legacy-model",
                "model_provider": "legacy-provider",
                "default_temperature": 0.7
            })
            .to_string(),
        )
        .unwrap();
    store
        .upsert(
            &conflict_tenant,
            &json!({
                "default_model": "current-model",
                "model": "legacy-model",
                "default_provider": "current-provider",
                "model_provider": "legacy-provider",
                "default_temperature": 0.7
            })
            .to_string(),
        )
        .unwrap();

    let legacy = load_config_for_tenant_from_store(
        &store,
        &legacy_tenant,
        None,
        &config_dir,
        config_dir.join("legacy-workspace"),
        ConfigResolutionSource::DefaultConfigDir,
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(legacy.default_model.as_deref(), Some("legacy-model"));
    assert_eq!(legacy.default_provider.as_deref(), Some("legacy-provider"));

    let conflict = load_config_for_tenant_from_store(
        &store,
        &conflict_tenant,
        None,
        &config_dir,
        config_dir.join("conflict-workspace"),
        ConfigResolutionSource::DefaultConfigDir,
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(conflict.default_model.as_deref(), Some("current-model"));
    assert_eq!(conflict.default_provider.as_deref(), Some("current-provider"));
}

#[tokio::test]
async fn load_config_from_store_rejects_corrupt_sections() {
    let temp_home = tempfile::tempdir().unwrap();
    let config_dir = temp_home.path().join("config");
    tokio::fs::create_dir_all(&config_dir).await.unwrap();
    let database = GlobalDatabase::new(temp_home.path().join("database/_index.sqlite3")).unwrap();
    let store = SystemConfigStore::new(database.clone()).unwrap();
    let tenant = TenantScope::new("platform", "company").unwrap();
    for payload in ["{", "[]"] {
        assert!(store.upsert(&tenant, payload).is_err());
        assert!(store.get(&tenant).unwrap().is_none());
    }

    store.upsert(&tenant, r#"{"runtime":{}}"#).unwrap();
    database
        .connect_sqlite()
        .unwrap()
        .execute(
            "UPDATE system_config_sections SET payload_json = '{'
             WHERE platform_id = 'platform' AND company_id = 'company' AND section_key = 'runtime'",
            [],
        )
        .unwrap();

    let error = load_config_for_tenant_from_store(
        &store,
        &tenant,
        None,
        &config_dir,
        config_dir.join("workspace"),
        ConfigResolutionSource::DefaultConfigDir,
        |_| {},
    )
    .await
    .unwrap_err();
    assert!(format!("{error:#}").contains("decode config section"));
}

#[tokio::test]
async fn load_config_rejects_invalid_project_override_without_mutating_base() {
    let temp_home = tempfile::tempdir().unwrap();
    let config_dir = temp_home.path().join("config");
    let project_dir = temp_home.path().join("project");
    tokio::fs::create_dir_all(&config_dir).await.unwrap();
    tokio::fs::create_dir_all(&project_dir).await.unwrap();

    let store = SystemConfigStore::new(
        GlobalDatabase::new(temp_home.path().join("database/_index.sqlite3")).unwrap(),
    )
    .unwrap();
    let tenant = TenantScope::new("platform", "company").unwrap();
    let base_payload = json!({
        "default_model": "database-model",
        "gateway": { "host": "127.0.0.1" }
    })
    .to_string();
    store.upsert(&tenant, &base_payload).unwrap();

    let project_key = project_dir.to_str().unwrap();
    store.upsert_project(&tenant, project_key, "[]").unwrap();

    let error = load_config_for_tenant_from_store(
        &store,
        &tenant,
        Some(&project_dir),
        &config_dir,
        project_dir.clone(),
        ConfigResolutionSource::DefaultConfigDir,
        |_| {},
    )
    .await
    .unwrap_err();

    assert!(error.to_string().contains("tenant project config payload root must be an object"));
    assert_eq!(store.get(&tenant).unwrap().as_deref(), Some(base_payload.as_str()));
    assert_eq!(store.get_project(&tenant, project_key).unwrap().as_deref(), Some("[]"));

    let missing_tenant = TenantScope::new("platform", "missing-company").unwrap();
    let missing = load_config_for_tenant_from_store(
        &store,
        &missing_tenant,
        Some(&project_dir),
        &config_dir,
        project_dir.clone(),
        ConfigResolutionSource::DefaultConfigDir,
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(missing.default_provider.as_deref(), Some("shiju"));
    assert!(store.get(&missing_tenant).unwrap().is_some());
    assert_eq!(store.get_project(&missing_tenant, project_key).unwrap(), None);

    for (contents, expected_error) in [
        (r#"{"gateway":{"host":""}}"#, "gateway.host must not be empty"),
        (r#"{"api_key":"enc2:not-hex"}"#, "Failed to decrypt config.api_key"),
    ] {
        store.upsert_project(&tenant, project_key, contents).unwrap();
        let error = load_config_for_tenant_from_store(
            &store,
            &tenant,
            Some(&project_dir),
            &config_dir,
            project_dir.clone(),
            ConfigResolutionSource::DefaultConfigDir,
            |_| {},
        )
        .await
        .unwrap_err();

        assert!(error.to_string().contains(expected_error), "unexpected error: {error:#}");
        assert_eq!(store.get(&tenant).unwrap().as_deref(), Some(base_payload.as_str()));
        assert_eq!(store.get_project(&tenant, project_key).unwrap().as_deref(), Some(contents));
        assert!(!project_dir.join(".vibewindow.json").exists());
    }
}

#[tokio::test]
async fn load_config_with_unavailable_channel_secret_keeps_gateway_configuration() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("vibewindow.json");
    tokio::fs::write(
        &path,
        serde_json::to_vec(&json!({
            "channels_config": {"cli":true, "dingtalk": {
                "client_id":"fixture", "client_secret":"enc2:not-hex"
            }},
            "gateway": {"port":14682}
        }))
        .unwrap(),
    )
    .await
    .unwrap();
    let loaded = load_config_from_json_root(
        &path,
        tmp.path().join("workspace"),
        tmp.path(),
        ConfigResolutionSource::DefaultConfigDir,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(loaded.gateway.port, 14682);
    assert!(loaded.channels_config.unavailable_channels.contains("dingtalk:default"));
    assert!(loaded.channels_config.available_channels().dingtalk.is_none());
    assert_eq!(loaded.channels_config.dingtalk.unwrap().client_secret, "enc2:not-hex");
}

#[tokio::test]
async fn agent_config_cleanup_global_agents_ignore_project_override() {
    let home = tempfile::tempdir().unwrap();
    let store =
        SystemConfigStore::new(GlobalDatabase::new(home.path().join("db.sqlite3")).unwrap())
            .unwrap();
    let tenant = TenantScope::new("cleanup", "one").unwrap();
    store
        .upsert(
            &tenant,
            &json!({"agents":{"main":{"provider":"", "model":"", "description":"global"}}})
                .to_string(),
        )
        .unwrap();
    for name in ["a", "b"] {
        let project = home.path().join(name);
        std::fs::create_dir_all(&project).unwrap();
        let payload =
            json!({"agents":{"main":{"description":name}},"default_temperature":0.3}).to_string();
        store.upsert_project(&tenant, project.to_str().unwrap(), &payload).unwrap();
        let loaded = load_config_for_tenant_from_store(
            &store,
            &tenant,
            Some(&project),
            home.path(),
            project.clone(),
            ConfigResolutionSource::DefaultConfigDir,
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(loaded.agents["main"].description.as_deref(), Some("global"));
        assert_eq!(loaded.default_temperature, 0.3);
        assert_eq!(
            store.get_project(&tenant, project.to_str().unwrap()).unwrap().unwrap(),
            payload
        );
    }
}

#[test]
fn decode_json_config_direct_value_preserves_unknown_and_retired_key_diagnostics() {
    let temp = tempfile::tempdir().unwrap();
    let payload = json!({
        "default_model": "gpt-5",
        "model": "legacy-ignored-when-default-present",
        "unknown_top_level": {"nested": 1},
        "gateway": {
            "port": 18888,
            "unknown_gateway_field": true
        },
        "agents": {
            "main": {
                "provider": "",
                "model": "",
                "tool_policy": "retired-value"
            }
        }
    });

    let (parsed, ignored_paths) =
        crate::schema::config_load::deserialize_config_value(payload.clone()).unwrap();
    assert_eq!(parsed.default_model.as_deref(), Some("gpt-5"));
    assert_eq!(parsed.gateway.port, 18888);
    assert!(ignored_paths.iter().any(|path| path == "unknown_top_level"));
    assert!(ignored_paths.iter().any(|path| path == "gateway.unknown_gateway_field"));
    assert!(
        ignored_paths
            .iter()
            .any(|path| path == "agents.main.tool_policy" && is_retired_agent_tool_policy(path))
    );

    let decoded = crate::schema::config_load::decode_json_config_with_environment(
        payload,
        &config_json_path(temp.path()),
        temp.path().to_path_buf(),
        temp.path(),
        |_| {},
    )
    .unwrap();
    assert_eq!(decoded.default_model.as_deref(), Some("gpt-5"));
    assert_eq!(decoded.gateway.port, 18888);
}

#[test]
fn schema_unknown_key_collector_accepts_aliases_dynamic_maps_and_flags_nested_unknowns() {
    let payload = json!({
        "model": "legacy-model",
        "model_provider": "legacy-provider",
        "providers": {
            "custom": {
                "arbitrary_nested": {"deep": true}
            }
        },
        "mcpServers": [
            {"name": "demo", "custom_flag": true}
        ],
        "agents": {
            "main": {
                "provider": "",
                "model": "",
                "prompt": "legacy prompt alias",
                "tools": ["file_read"],
                "skills": ["pdf"],
                "runtime": {"kind": "acp", "backend": "codex"},
                "defaults": {
                    "model": {
                        "mode": "fixed",
                        "value": {"provider": "openai", "model": "gpt-5"}
                    },
                    "permission": {
                        "mode": "fixed",
                        "value": {"*": "allow"}
                    }
                },
                "options": {"custom_opt": 42},
                "permission": {"*": "allow"}
            }
        },
        "channels_config": {
            "cli": true,
            "email": {
                "imap_host": "imap.example.com",
                "smtp_host": "smtp.example.com",
                "username": "user",
                "password": "secret",
                "from_address": "user@example.com",
                "poll_interval_secs": 300
            },
            "dingtalk": {
                "client_id": "id",
                "client_secret": "sec",
                "unknown_dingtalk_key": true
            }
        },
        "computer_control": {
            "users": {
                "u1": {
                    "native_apps": true,
                    "chrome": true
                }
            }
        },
        "embedding_routes": [
            {
                "hint": "semantic",
                "provider": "openai",
                "model": "text-embedding-3-small",
                "unknown_route_key": 1
            }
        ],
        "acp": {
            "codex": {
                "command": "codex-acp",
                "unknown_acp_key": "ignored"
            }
        },
        "workspace_dir": "/should-be-ignored-as-skipped"
    });

    let (parsed, ignored_paths) =
        crate::schema::config_load::deserialize_config_value(payload).unwrap();
    assert_eq!(parsed.default_model.as_deref(), Some("legacy-model"));
    assert_eq!(parsed.default_provider.as_deref(), Some("legacy-provider"));
    assert_eq!(parsed.agents["main"].system_prompt.as_deref(), Some("legacy prompt alias"));
    assert_eq!(parsed.agents["main"].allowed_tools, vec!["file_read".to_string()]);
    assert_eq!(parsed.agents["main"].allowed_skills, vec!["pdf".to_string()]);
    assert_eq!(parsed.channels_config.email.as_ref().unwrap().idle_timeout_secs, 300);

    let mut sorted = ignored_paths;
    sorted.sort();
    assert_eq!(
        sorted,
        vec![
            "acp.codex.unknown_acp_key".to_string(),
            "channels_config.dingtalk.unknown_dingtalk_key".to_string(),
            "embedding_routes.0.unknown_route_key".to_string(),
            "workspace_dir".to_string(),
        ]
    );
}

#[test]
fn parse_config_contents_decodes_json_and_toml_without_serde_ignored() {
    let from_json = crate::schema::config_io::parse_config_contents(
        r#"{"default_model":"gpt-5","unknown_top":{"nested":1},"gateway":{"port":19001}}"#,
    )
    .unwrap();
    assert_eq!(from_json.default_model.as_deref(), Some("gpt-5"));
    assert_eq!(from_json.gateway.port, 19001);

    let from_toml = crate::schema::config_io::parse_config_contents(
        "default_model = \"claude-sonnet\"\nunknown_toml = 1\n[Gateway]\nport = 19002\n",
    )
    .unwrap();
    assert_eq!(from_toml.default_model.as_deref(), Some("claude-sonnet"));
    assert_eq!(from_toml.gateway.port, 19002);

    let invalid_toml =
        crate::schema::config_io::parse_config_contents("default_temperature = \"warm\"\n")
            .unwrap_err()
            .to_string();
    assert!(invalid_toml.contains("Failed to deserialize TOML config"));
}
