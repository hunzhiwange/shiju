use super::*;
use agent_database::GlobalDatabase;
use app_settings_store::settings_store::GatewaySettingsStore;
use vw_api_transport::id::TenantScope;

#[test]
fn config_bridge_sets_and_loads_unique_field() {
    let home = tempfile::tempdir().expect("temporary home");
    let database = GlobalDatabase::for_home(home.path()).expect("global database");
    let store = GatewaySettingsStore::new(database).expect("gateway settings store");
    let key = format!("app_tests_bridge_{}", std::process::id());
    let tenant = TenantScope::default();

    set_config_field_with_store_result(
        Ok(store.clone()),
        &tenant,
        &key,
        serde_json::json!({"enabled": true}),
    );
    let config = load_app_config_from_store_result(Ok(store), &tenant);

    assert_eq!(config[&key]["enabled"], true);
}

#[test]
fn ui_config_round_trips_through_gateway_settings() {
    let home = tempfile::tempdir().expect("temporary home");
    let database = GlobalDatabase::for_home(home.path()).expect("global database");
    let store = GatewaySettingsStore::new(database.clone()).expect("gateway settings store");
    let legacy_path =
        config_runtime_paths::home_config_dir(home.path()).join("storage/desktop/preferences.json");
    std::fs::create_dir_all(legacy_path.parent().expect("legacy parent"))
        .expect("create legacy directory");
    std::fs::write(&legacy_path, r#"{"legacy":true}"#).expect("write legacy ui config");

    assert_eq!(
        load_app_config_from_store(&store, &TenantScope::default()).expect("load empty ui config"),
        serde_json::json!({})
    );
    set_config_field_in_store(
        &store,
        &TenantScope::default(),
        "panel",
        serde_json::json!({"enabled": true}),
    )
    .expect("save ui config");

    let reopened = GatewaySettingsStore::new(database).expect("reopen gateway settings store");
    let cfg =
        load_app_config_from_store(&reopened, &TenantScope::default()).expect("reload ui config");
    assert_eq!(cfg["panel"]["enabled"], true);
    let stored = reopened
        .get(&TenantScope::default(), "desktop.preferences", "default")
        .expect("read ui config")
        .expect("stored ui config");
    assert_eq!(serde_json::from_str::<Value>(&stored).expect("stored json"), cfg);
    assert_eq!(
        std::fs::read_to_string(&legacy_path).expect("legacy ui config remains"),
        r#"{"legacy":true}"#
    );
}

#[test]
fn ui_config_isolates_the_same_key_across_tenants() {
    let home = tempfile::tempdir().expect("temporary home");
    let database = GlobalDatabase::for_home(home.path()).expect("global database");
    let store = GatewaySettingsStore::new(database).expect("gateway settings store");
    let tenant_a = TenantScope::new("platform-a", "company-a").expect("tenant A");
    let tenant_b = TenantScope::new("platform-b", "company-b").expect("tenant B");

    set_config_field_in_store(&store, &tenant_a, "archived", serde_json::json!(["shared"]))
        .expect("save tenant A config");
    set_config_field_in_store(&store, &tenant_b, "archived", serde_json::json!(["other"]))
        .expect("save tenant B config");

    assert_eq!(
        load_app_config_from_store(&store, &tenant_a).expect("load tenant A")["archived"],
        serde_json::json!(["shared"])
    );
    assert_eq!(
        load_app_config_from_store(&store, &tenant_b).expect("load tenant B")["archived"],
        serde_json::json!(["other"])
    );
}

#[test]
fn load_app_config_treats_non_object_payloads_as_empty() {
    let home = tempfile::tempdir().expect("temporary home");
    let database = GlobalDatabase::for_home(home.path()).expect("global database");
    let store = GatewaySettingsStore::new(database).expect("gateway settings store");
    let tenant = TenantScope::default();

    for payload in ["null", "[]", r#""scalar""#, "42", "true"] {
        store
            .upsert(&tenant, UI_CONFIG_NAMESPACE, UI_CONFIG_KEY, payload)
            .expect("store non-object payload");

        assert_eq!(
            load_app_config_from_store(&store, &tenant).expect("load non-object payload"),
            serde_json::json!({}),
            "payload {payload} should not become UI config"
        );
    }
}

#[test]
fn load_app_config_reports_malformed_json() {
    let home = tempfile::tempdir().expect("temporary home");
    let database = GlobalDatabase::for_home(home.path()).expect("global database");
    let store = GatewaySettingsStore::new(database).expect("gateway settings store");
    let tenant = TenantScope::default();
    store
        .upsert(&tenant, UI_CONFIG_NAMESPACE, UI_CONFIG_KEY, r#"{"panel":true"#)
        .expect("store malformed payload");

    let error = load_app_config_from_store(&store, &tenant).expect_err("reject malformed payload");

    assert!(error.to_string().contains("decode desktop UI config"), "unexpected error: {error:#}");
}

#[test]
fn set_config_field_preserves_siblings_and_replaces_existing_field() {
    let home = tempfile::tempdir().expect("temporary home");
    let database = GlobalDatabase::for_home(home.path()).expect("global database");
    let store = GatewaySettingsStore::new(database).expect("gateway settings store");
    let tenant = TenantScope::default();
    store
        .upsert(
            &tenant,
            UI_CONFIG_NAMESPACE,
            UI_CONFIG_KEY,
            r#"{"panel":{"enabled":false},"theme":"dark"}"#,
        )
        .expect("store initial config");

    set_config_field_in_store(&store, &tenant, "panel", serde_json::json!({"enabled": true}))
        .expect("replace panel config");

    assert_eq!(
        load_app_config_from_store(&store, &tenant).expect("load updated config"),
        serde_json::json!({
            "panel": {"enabled": true},
            "theme": "dark",
        })
    );
}

#[test]
fn set_config_field_rejects_malformed_existing_payload_without_overwriting_it() {
    let home = tempfile::tempdir().expect("temporary home");
    let database = GlobalDatabase::for_home(home.path()).expect("global database");
    let store = GatewaySettingsStore::new(database).expect("gateway settings store");
    let tenant = TenantScope::default();
    let malformed = r#"{"panel":true"#;
    store
        .upsert(&tenant, UI_CONFIG_NAMESPACE, UI_CONFIG_KEY, malformed)
        .expect("store malformed payload");

    let error = set_config_field_in_store(&store, &tenant, "theme", serde_json::json!("dark"))
        .expect_err("malformed config must not be replaced");

    assert!(error.to_string().contains("decode desktop UI config"));
    assert_eq!(
        store.get(&tenant, UI_CONFIG_NAMESPACE, UI_CONFIG_KEY).expect("read payload").as_deref(),
        Some(malformed)
    );
}

#[test]
fn ui_config_public_wrapper_helpers_fallback_on_store_errors() {
    let tenant = TenantScope::default();
    let load =
        load_app_config_from_store_result(Err(anyhow::anyhow!("settings unavailable")), &tenant);
    assert_eq!(load, serde_json::json!({}));

    set_config_field_with_store_result(
        Err(anyhow::anyhow!("settings unavailable")),
        &tenant,
        "theme",
        serde_json::json!("dark"),
    );
}

#[test]
fn ui_config_public_wrappers_use_runtime_settings_store() {
    let home = tempfile::tempdir().expect("temporary home");
    let _override = override_settings_home_for_test(home.path().to_path_buf());

    set_config_field(&TenantScope::default(), "theme", serde_json::json!("dark"));
    let cfg = load_app_config(&TenantScope::default());

    assert_eq!(cfg["theme"], "dark");
}

#[test]
fn acp_model_source_contract_persists_isolated_sessions_and_tenants_without_secrets() {
    let home = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::for_home(home.path()).unwrap();
    let store = GatewaySettingsStore::new(database.clone()).unwrap();
    let a = TenantScope::new("platform", "a").unwrap();
    let b = TenantScope::new("platform", "b").unwrap();
    let selections = serde_json::json!({
        "session-a": {"source": "cli_local", "provider_id": "provider-a", "model": "provider-a/model"},
        "session-b": {"source": "session_model", "provider_id": "provider-b", "model": "provider-b/model"}
    });
    set_config_field_in_store(&store, &a, "acp_session_models", selections.clone()).unwrap();
    set_config_field_in_store(
        &store,
        &b,
        "acp_session_models",
        serde_json::json!({
            "session-a": {"source": "session_model", "model": "other/model"}
        }),
    )
    .unwrap();
    let reopened = GatewaySettingsStore::new(database).unwrap();
    assert_eq!(
        load_app_config_from_store(&reopened, &a).unwrap()["acp_session_models"],
        selections
    );
    assert_eq!(
        load_app_config_from_store(&reopened, &b).unwrap()["acp_session_models"]["session-a"]["model"],
        "other/model"
    );
    for invalid in [
        serde_json::json!({"session-a": {"source": "fallback"}}),
        serde_json::json!({"session-a": {"source": "session_model", "api_key": "secret-marker"}}),
        serde_json::json!({"session-a": {"source": "cli_local", "token": "secret-marker"}}),
    ] {
        assert!(set_config_field_in_store(&reopened, &a, "acp_session_models", invalid).is_err());
    }
    let stored = reopened.get(&a, UI_CONFIG_NAMESPACE, UI_CONFIG_KEY).unwrap().unwrap();
    assert!(!stored.contains("secret-marker"));
    assert_eq!(
        load_app_config_from_store(&reopened, &a).unwrap()["acp_session_models"],
        selections
    );
}

#[test]
fn acp_model_source_contract_rejects_invalid_persisted_source() {
    let home = tempfile::tempdir().unwrap();
    let store = GatewaySettingsStore::new(GlobalDatabase::for_home(home.path()).unwrap()).unwrap();
    let tenant = TenantScope::default();
    store
        .upsert(
            &tenant,
            UI_CONFIG_NAMESPACE,
            UI_CONFIG_KEY,
            r#"{"acp_session_models":{"session":{"source":"fallback"}}}"#,
        )
        .unwrap();
    assert!(load_app_config_from_store(&store, &tenant).is_err());
}

#[test]
fn runtime_settings_store_caches_per_home_path_without_repeat_ddl() {
    let home = tempfile::tempdir().expect("temporary home");
    let first =
        runtime_settings_store_for_home(home.path()).expect("initial runtime settings store");
    first
        .upsert(&TenantScope::default(), UI_CONFIG_NAMESPACE, UI_CONFIG_KEY, r#"{"cached":true}"#)
        .expect("seed setting");

    // Hold a SQLite write lock so any repeated BEGIN IMMEDIATE DDL would block/fail if not cached.
    let db = GlobalDatabase::for_home(home.path()).expect("global database");
    let mut writer = db.connect_sqlite().expect("sqlite writer");
    let tx = writer
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .expect("hold write transaction");
    let second =
        runtime_settings_store_for_home(home.path()).expect("cached runtime settings store");
    let cfg = load_app_config_from_store(&second, &TenantScope::default()).expect("read config");
    assert_eq!(cfg["cached"], true);
    tx.rollback().expect("release write transaction");
}
