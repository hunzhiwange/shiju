use anyhow::Result;
use vw_api_transport::id::TenantScope;

use super::SystemConfigStore;
use agent_database::GlobalDatabase;
use secret_store::gateway_skey_store::{GatewaySkeyReplacement, GatewaySkeyStore};

#[test]
fn system_config_replacement_preserves_installed_builtin_mcp_servers() -> Result<()> {
    for_each_system_config_store_provider(|store, _| {
        for name in ["rustcodegraph", "browse"] {
            let tenant = TenantScope::new("mcp", name)?;
            let installed = serde_json::json!({"mcpServers": [{"name": name}, {"name": "custom"}]});
            store.upsert(&tenant, &installed.to_string())?;
            let error = store.upsert(&tenant, r#"{"mcpServers":[]}"#).unwrap_err();
            let expected = format!("builtin MCP server {name} cannot be deleted");
            assert!(format!("{error:#}").contains(&expected));
            assert!(store.upsert(&tenant, "{}").is_err());

            let disabled =
                serde_json::json!({"mcpServers": [{"enabled": false, "name": name}]}).to_string();
            store.upsert(&tenant, &disabled)?;
            assert_eq!(store.get(&tenant)?.as_deref(), Some(disabled.as_str()));
        }
        Ok(())
    })
}

#[test]
fn system_config_store_isolates_platform_and_company_rows() -> Result<()> {
    for_each_system_config_store_provider(|store, _| system_config_store_isolation(store))?;
    Ok(())
}

fn system_config_store_isolation(store: &SystemConfigStore) -> Result<()> {
    let tenant_a = TenantScope::new("platform-a", "company-a")?;
    let same_platform = TenantScope::new("platform-a", "company-b")?;
    let same_company = TenantScope::new("platform-b", "company-a")?;

    assert_eq!(store.get(&tenant_a)?, None);
    assert_eq!(store.get(&same_platform)?, None);
    assert_eq!(store.get(&same_company)?, None);

    store.upsert(&tenant_a, r#"{"shared_key":"tenant-a"}"#)?;
    store.upsert(&same_platform, r#"{"shared_key":"company-b"}"#)?;
    store.upsert(&same_company, r#"{"shared_key":"platform-b"}"#)?;

    assert_eq!(store.get(&tenant_a)?.as_deref(), Some(r#"{"shared_key":"tenant-a"}"#));
    assert_eq!(store.get(&same_platform)?.as_deref(), Some(r#"{"shared_key":"company-b"}"#));
    assert_eq!(store.get(&same_company)?.as_deref(), Some(r#"{"shared_key":"platform-b"}"#));

    store.upsert(&tenant_a, r#"{"shared_key":"tenant-a-updated"}"#)?;

    assert_eq!(store.get(&tenant_a)?.as_deref(), Some(r#"{"shared_key":"tenant-a-updated"}"#));
    assert_eq!(store.get(&same_platform)?.as_deref(), Some(r#"{"shared_key":"company-b"}"#));
    assert_eq!(store.get(&same_company)?.as_deref(), Some(r#"{"shared_key":"platform-b"}"#));
    Ok(())
}

#[test]
fn project_config_store_isolates_tenants_and_project_paths() -> Result<()> {
    for_each_system_config_store_provider(|store, _| project_config_store_isolation(store))?;
    Ok(())
}

fn project_config_store_isolation(store: &SystemConfigStore) -> Result<()> {
    let tenant_a = TenantScope::new("platform-a", "company-a")?;
    let tenant_b = TenantScope::new("platform-a", "company-b")?;
    let project_a = "/workspace/project-a";
    let project_b = "/workspace/project-b";

    assert_eq!(store.get_project(&tenant_a, project_a)?, None);
    assert_eq!(store.get_project(&tenant_a, project_b)?, None);
    assert_eq!(store.get_project(&tenant_b, project_a)?, None);

    store.upsert_project(&tenant_a, project_a, r#"{"model":"tenant-a-project-a"}"#)?;
    store.upsert_project(&tenant_a, project_b, r#"{"model":"tenant-a-project-b"}"#)?;
    store.upsert_project(&tenant_b, project_a, r#"{"model":"tenant-b-project-a"}"#)?;

    assert_eq!(
        store.get_project(&tenant_a, project_a)?.as_deref(),
        Some(r#"{"model":"tenant-a-project-a"}"#)
    );
    assert_eq!(
        store.get_project(&tenant_a, project_b)?.as_deref(),
        Some(r#"{"model":"tenant-a-project-b"}"#)
    );
    assert_eq!(
        store.get_project(&tenant_b, project_a)?.as_deref(),
        Some(r#"{"model":"tenant-b-project-a"}"#)
    );
    Ok(())
}

#[test]
fn system_config_store_keeps_sqlite_path_contract() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let database = GlobalDatabase::for_home(temp_dir.path())?;
    let expected_path = config_runtime_paths::global_database_path(temp_dir.path());
    assert_eq!(database.path(), expected_path);
    assert_eq!(
        database.path().file_name().and_then(|name| name.to_str()),
        Some("vibe-window.sqlite3")
    );
    assert_eq!(
        database.path().parent().and_then(|path| path.file_name()).and_then(|name| name.to_str()),
        Some("database")
    );

    Ok(())
}

#[test]
fn system_config_store_reports_sqlite_schema_initialization_failure() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let database_path = temp_dir.path().join("invalid.sqlite3");
    let database = GlobalDatabase::new(&database_path)?;
    std::fs::write(&database_path, b"not a SQLite database")?;

    let _ = SystemConfigStore::new(database).expect_err("invalid database must be rejected");
    assert!(database_path.is_file());
    Ok(())
}

#[test]
fn system_config_store_conditional_write_preserves_winner_and_rolls_back_skeys() -> Result<()> {
    for_each_system_config_store_provider(|store, database| {
        let tenant = TenantScope::new("platform", "company")?;
        let other = TenantScope::new("platform", "other")?;
        let skey_store = GatewaySkeyStore::new(database.clone())?;
        let skey = serde_json::from_value::<config_gateway::GatewaySkey>(
            serde_json::json!({"skey_hash": "a".repeat(64)}),
        )?;
        let initial = GatewaySkeyReplacement::new(std::slice::from_ref(&skey))?;
        let original = r#"{"version":1}"#;
        assert!(store.compare_and_swap(&tenant, None, original, Some(&initial))?);
        let original_skeys = skey_store.load(&tenant)?;
        assert_eq!(original_skeys.len(), 1);
        assert!(!store.compare_and_swap(&tenant, None, "{}", None)?);

        let barrier = std::sync::Barrier::new(2);
        let editor = r#"{"version":2}"#;
        let terminal = r#"{"version":3}"#;
        let (editor_won, terminal_won) = std::thread::scope(|scope| {
            let editor_write = scope.spawn(|| {
                barrier.wait();
                store.compare_and_swap(&tenant, Some(original), editor, None)
            });
            let terminal_write = scope.spawn(|| {
                barrier.wait();
                store.compare_and_swap(&tenant, Some(original), terminal, None)
            });
            Ok::<_, anyhow::Error>((editor_write.join().unwrap()?, terminal_write.join().unwrap()?))
        })?;
        assert_ne!(editor_won, terminal_won);
        let winner = if editor_won { editor } else { terminal };
        assert_eq!(store.get(&tenant)?.as_deref(), Some(winner));

        let duplicate = GatewaySkeyReplacement::new(&[skey.clone(), skey])?;
        assert!(store.compare_and_swap(&tenant, Some(winner), "{}", Some(&duplicate)).is_err());
        assert_eq!(store.get(&tenant)?.as_deref(), Some(winner));
        assert_eq!(skey_store.load(&tenant)?, original_skeys);
        assert_eq!(store.get(&other)?, None);
        assert!(skey_store.load(&other)?.is_empty());
        Ok(())
    })
}

#[test]
fn system_config_store_updates_only_changed_rows() -> Result<()> {
    use agent_database::config::DatabaseProvider;

    for_each_system_config_store_provider(|store, database| {
        let tenant = TenantScope::new("platform", "company")?;
        let initial = r#"{"app_ui":{"system_settings":{"editor_font_size":14}},"model":null,"unknown":[1,true]}"#;
        store.upsert(&tenant, initial)?;
        let set_timestamp = "UPDATE system_config_sections SET updated_at_ms = 7
                             WHERE platform_id = 'platform' AND company_id = 'company'";
        match database.provider() {
            DatabaseProvider::Sqlite => {
                database.connect_sqlite()?.execute(set_timestamp, [])?;
            }
            DatabaseProvider::Postgres => {
                database.connect_postgres()?.execute(set_timestamp, &[])?;
            }
        }

        let read_sections = || -> Result<Vec<(String, i64)>> {
            let sql = "SELECT section_key, updated_at_ms FROM system_config_sections
                       WHERE platform_id = 'platform' AND company_id = 'company' ORDER BY section_key";
            match database.provider() {
                DatabaseProvider::Sqlite => {
                    let connection = database.connect_sqlite()?;
                    let mut statement = connection.prepare(sql)?;
                    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
                    Ok(rows.collect::<rusqlite::Result<_>>()?)
                }
                DatabaseProvider::Postgres => database
                    .connect_postgres()?
                    .query(sql, &[])?
                    .iter()
                    .map(|row| Ok((row.try_get(0)?, row.try_get(1)?)))
                    .collect(),
            }
        };

        let snapshot = store.get(&tenant)?.expect("allocated tenant config");
        assert_eq!(snapshot, initial);
        assert_eq!(
            read_sections()?,
            vec![("app_ui".into(), 7), ("model".into(), 7), ("unknown".into(), 7)],
        );

        let next = r#"{"app_ui":{"system_settings":{"editor_font_size":16}},"model":null}"#;
        assert!(store.compare_and_swap(&tenant, Some(&snapshot), next, None)?);
        let rows = read_sections()?;
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].0, "app_ui");
        assert_ne!(rows[0].1, 7);
        assert_eq!(rows[1], ("model".into(), 7));
        assert_eq!(store.get(&tenant)?.as_deref(), Some(next));

        store.upsert(&tenant, "{}")?;
        assert!(read_sections()?.is_empty());
        let reopened = SystemConfigStore::new(database.clone())?;
        assert_eq!(reopened.get(&tenant)?.as_deref(), Some("{}"));
        assert!(!reopened.compare_and_swap(&tenant, None, next, None)?);
        Ok(())
    })
}

fn for_each_system_config_store_provider(
    mut check: impl FnMut(&SystemConfigStore, &GlobalDatabase) -> Result<()>,
) -> Result<()> {
    let sqlite_home = tempfile::tempdir()?;
    let sqlite_db = GlobalDatabase::for_home(sqlite_home.path())?;
    let sqlite_store = SystemConfigStore::new(sqlite_db.clone())?;
    check(&sqlite_store, &sqlite_db)?;

    let postgres_fixture = agent_database::test_support::postgres_test_database!();
    let postgres_store = SystemConfigStore::new(postgres_fixture.database().clone())?;
    check(&postgres_store, postgres_fixture.database())?;
    postgres_fixture.cleanup()?;
    Ok(())
}

#[test]
fn config_cache_hits_invalidates_on_write_and_refreshes_on_external_sqlite_update() -> Result<()> {
    use crate::runtime_schema::config_load::load_cached_config_from_store_sync;
    use crate::schema::workspace::ConfigResolutionSource;
    use crate::store::{config_revision, subscribe_config_changes};
    use std::sync::Arc;

    let temp_dir = tempfile::tempdir()?;
    let config_dir = temp_dir.path().join("config");
    let workspace_dir = config_dir.join("workspace");
    std::fs::create_dir_all(&workspace_dir)?;

    let database = GlobalDatabase::new(temp_dir.path().join("database/vibe-window.sqlite3"))?;
    let store = SystemConfigStore::new(database.clone())?;
    let tenant = TenantScope::new("cache-platform", "cache-company")?;
    let mut watcher = subscribe_config_changes();

    let rev_before = config_revision();
    store.upsert(&tenant, r#"{"default_model":"model-v1","default_temperature":0.4}"#)?;
    assert!(config_revision() > rev_before);
    assert!(watcher.has_changed().unwrap_or(false));
    let _ = watcher.borrow_and_update();

    let (first, version_1) = load_cached_config_from_store_sync(
        &store,
        &tenant,
        None,
        &config_dir,
        workspace_dir.clone(),
        ConfigResolutionSource::DefaultConfigDir,
        false,
        false,
    )?;
    assert_eq!(first.default_model.as_deref(), Some("model-v1"));
    assert!(version_1.is_some());

    let (second, version_2) = load_cached_config_from_store_sync(
        &store,
        &tenant,
        None,
        &config_dir,
        workspace_dir.clone(),
        ConfigResolutionSource::DefaultConfigDir,
        false,
        false,
    )?;
    assert!(Arc::ptr_eq(&first, &second), "unchanged config read must hit Arc<Config> cache");
    assert_eq!(version_1, version_2);

    // In-process store write must immediately invalidate the cache.
    store.upsert(&tenant, r#"{"default_model":"model-v2","default_temperature":0.5}"#)?;
    let (third, version_3) = load_cached_config_from_store_sync(
        &store,
        &tenant,
        None,
        &config_dir,
        workspace_dir.clone(),
        ConfigResolutionSource::DefaultConfigDir,
        false,
        false,
    )?;
    assert!(!Arc::ptr_eq(&second, &third));
    assert_ne!(version_2, version_3);
    assert_eq!(third.default_model.as_deref(), Some("model-v2"));

    // Project override write must invalidate project-scoped cached entries.
    let project_root = temp_dir.path().join("project-a");
    std::fs::create_dir_all(&project_root)?;
    let (proj_1, _) = load_cached_config_from_store_sync(
        &store,
        &tenant,
        Some(&project_root),
        &config_dir,
        project_root.clone(),
        ConfigResolutionSource::DefaultConfigDir,
        false,
        false,
    )?;
    let (proj_1_hit, _) = load_cached_config_from_store_sync(
        &store,
        &tenant,
        Some(&project_root),
        &config_dir,
        project_root.clone(),
        ConfigResolutionSource::DefaultConfigDir,
        false,
        false,
    )?;
    assert!(Arc::ptr_eq(&proj_1, &proj_1_hit));
    assert_eq!(proj_1.default_model.as_deref(), Some("model-v2"));

    store.upsert_project(
        &tenant,
        project_root.to_str().unwrap(),
        r#"{"default_model":"project-model-v1"}"#,
    )?;
    let (proj_2, _) = load_cached_config_from_store_sync(
        &store,
        &tenant,
        Some(&project_root),
        &config_dir,
        project_root.clone(),
        ConfigResolutionSource::DefaultConfigDir,
        false,
        false,
    )?;
    assert!(!Arc::ptr_eq(&proj_1, &proj_2));
    assert_eq!(proj_2.default_model.as_deref(), Some("project-model-v1"));

    // External SQLite connection write bypassing SystemConfigStore must trigger PRAGMA data_version refresh.
    let rev_before_external = config_revision();
    database.connect_sqlite()?.execute(
        "UPDATE system_config_sections
         SET payload_json = '\"model-external-v3\"'
         WHERE platform_id = 'cache-platform'
           AND company_id = 'cache-company'
           AND section_key = 'default_model'",
        [],
    )?;

    let (fourth, version_4) = load_cached_config_from_store_sync(
        &store,
        &tenant,
        None,
        &config_dir,
        workspace_dir.clone(),
        ConfigResolutionSource::DefaultConfigDir,
        false,
        false,
    )?;
    assert!(!Arc::ptr_eq(&third, &fourth));
    assert_ne!(version_3, version_4);
    assert_eq!(fourth.default_model.as_deref(), Some("model-external-v3"));
    assert!(config_revision() > rev_before_external);

    // Subsequent read after external update hits cache again.
    let (fifth, _) = load_cached_config_from_store_sync(
        &store,
        &tenant,
        None,
        &config_dir,
        workspace_dir,
        ConfigResolutionSource::DefaultConfigDir,
        false,
        false,
    )?;
    assert!(Arc::ptr_eq(&fourth, &fifth));
    Ok(())
}
