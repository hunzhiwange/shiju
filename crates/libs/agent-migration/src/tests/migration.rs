use super::super::*;
use super::test_config;
use agent_memory::{MemoryCategory, SqliteMemory};
use rusqlite::params;
use tempfile::TempDir;

#[tokio::test]
async fn migration_renames_conflicting_key() {
    let source = TempDir::new().unwrap();
    let target = TempDir::new().unwrap();

    let target_mem = SqliteMemory::new(target.path()).unwrap();
    target_mem.store("k", "new value", MemoryCategory::Core, None).await.unwrap();

    let source_db_dir = source.path().join("memory");
    std::fs::create_dir_all(&source_db_dir).unwrap();
    let source_db = source_db_dir.join("brain.db");
    let conn = Connection::open(&source_db).unwrap();
    conn.execute_batch("CREATE TABLE memories (key TEXT, content TEXT, category TEXT);").unwrap();
    conn.execute(
        "INSERT INTO memories (key, content, category) VALUES (?1, ?2, ?3)",
        params!["k", "old value", "core"],
    )
    .unwrap();

    let config = test_config(target.path());
    migrate_openclaw_memory(&config, Some(source.path().to_path_buf()), false).await.unwrap();

    let all = target_mem.list(None, None).await.unwrap();
    assert!(all.iter().any(|e| e.key == "k" && e.content == "new value"));
    assert!(all.iter().any(|e| e.key.starts_with("k__openclaw_") && e.content == "old value"));
}

#[tokio::test]
async fn dry_run_does_not_write() {
    let source = TempDir::new().unwrap();
    let target = TempDir::new().unwrap();
    let source_db_dir = source.path().join("memory");
    std::fs::create_dir_all(&source_db_dir).unwrap();

    let source_db = source_db_dir.join("brain.db");
    let conn = Connection::open(&source_db).unwrap();
    conn.execute_batch("CREATE TABLE memories (key TEXT, content TEXT, category TEXT);").unwrap();
    conn.execute(
        "INSERT INTO memories (key, content, category) VALUES (?1, ?2, ?3)",
        params!["dry", "run", "core"],
    )
    .unwrap();

    let config = test_config(target.path());
    migrate_openclaw_memory(&config, Some(source.path().to_path_buf()), true).await.unwrap();

    let target_mem = SqliteMemory::new(target.path()).unwrap();
    assert_eq!(target_mem.count().await.unwrap(), 0);
}

#[test]
fn missing_default_source_is_tolerated_for_preview() {
    let target = TempDir::new().unwrap();
    let config = test_config(target.path());
    let source = SourceWorkspace {
        path: target.path().join("missing-openclaw-workspace"),
        kind: SourceWorkspaceKind::Default,
    };

    let result = handle_missing_source_workspace(&config, &source, true);
    assert!(result.is_ok(), "dry-run preview should not fail for missing default source");
}

#[test]
fn missing_default_source_is_tolerated_for_execution() {
    let target = TempDir::new().unwrap();
    let config = test_config(target.path());
    let source = SourceWorkspace {
        path: target.path().join("missing-openclaw-workspace"),
        kind: SourceWorkspaceKind::Default,
    };

    let result = handle_missing_source_workspace(&config, &source, false);
    assert!(result.is_ok(), "default source absence should become a no-op");
}

#[test]
fn missing_explicit_source_still_fails() {
    let target = TempDir::new().unwrap();
    let config = test_config(target.path());
    let source = SourceWorkspace {
        path: target.path().join("missing-explicit-source"),
        kind: SourceWorkspaceKind::Explicit,
    };

    let err = handle_missing_source_workspace(&config, &source, true)
        .expect_err("explicit source must still error when missing");
    assert!(err.to_string().contains("OpenClaw workspace not found"));
}

#[test]
fn migration_target_rejects_none_backend() {
    let target = TempDir::new().unwrap();
    let mut config = test_config(target.path());
    config.memory.backend = "none".to_string();

    let err = target_memory_backend(&config)
        .err()
        .expect("backend=none should be rejected for migration target");
    assert!(err.to_string().contains("disables persistence"));
}
