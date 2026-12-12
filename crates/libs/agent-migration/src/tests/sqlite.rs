use super::super::*;
use agent_memory::MemoryCategory;
use rusqlite::params;
use tempfile::TempDir;

#[test]
fn sqlite_reader_supports_legacy_value_column() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("brain.db");

    let conn = Connection::open(&db_path).unwrap();

    conn.execute_batch("CREATE TABLE memories (key TEXT, value TEXT, type TEXT);").unwrap();

    conn.execute(
        "INSERT INTO memories (key, value, type) VALUES (?1, ?2, ?3)",
        params!["legacy_key", "legacy_value", "daily"],
    )
    .unwrap();

    let rows = read_openclaw_sqlite_entries(&db_path).unwrap();

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].key, "legacy_key");
    assert_eq!(rows[0].content, "legacy_value");
    assert_eq!(rows[0].category, MemoryCategory::Daily);
}

#[tokio::test]
async fn migration_skips_empty_content() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("brain.db");

    let conn = Connection::open(&db_path).unwrap();

    conn.execute_batch("CREATE TABLE memories (key TEXT, content TEXT, category TEXT);").unwrap();

    conn.execute(
        "INSERT INTO memories (key, content, category) VALUES (?1, ?2, ?3)",
        params!["empty_key", "   ", "core"],
    )
    .unwrap();

    let rows = read_openclaw_sqlite_entries(&db_path).unwrap();

    assert_eq!(rows.len(), 0, "entries with empty/whitespace content must be skipped");
}
