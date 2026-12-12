use super::*;
use crate::memory::MemoryCategory;

#[tokio::test]
async fn schema_has_fts5_table() {
    let (_tmp, mem) = temp_sqlite();
    let conn = mem.conn.lock();
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='memories_fts'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn schema_has_embedding_cache() {
    let (_tmp, mem) = temp_sqlite();
    let conn = mem.conn.lock();
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='embedding_cache'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn schema_memories_has_embedding_column() {
    let (_tmp, mem) = temp_sqlite();
    let conn = mem.conn.lock();
    let result = conn.execute_batch("SELECT embedding FROM memories LIMIT 0");
    assert!(result.is_ok());
}

#[tokio::test]
async fn fts5_syncs_on_insert() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("test_key", "unique_searchterm_xyz", MemoryCategory::Core, None).await.unwrap();

    let conn = mem.conn.lock();
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH '\"unique_searchterm_xyz\"'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn fts5_syncs_on_delete() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("del_key", "deletable_content_abc", MemoryCategory::Core, None).await.unwrap();
    mem.forget("del_key").await.unwrap();

    let conn = mem.conn.lock();
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH '\"deletable_content_abc\"'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn fts5_syncs_on_update() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("upd_key", "original_content_111", MemoryCategory::Core, None).await.unwrap();
    mem.store("upd_key", "updated_content_222", MemoryCategory::Core, None).await.unwrap();

    let conn = mem.conn.lock();
    let old: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH '\"original_content_111\"'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(old, 0);

    let new: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH '\"updated_content_222\"'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(new, 1);
}

#[tokio::test]
async fn schema_idempotent_reopen() {
    let tmp = TempDir::new().unwrap();
    {
        let mem = SqliteMemory::new(tmp.path()).unwrap();
        mem.store("k1", "v1", MemoryCategory::Core, None).await.unwrap();
    }
    let mem2 = SqliteMemory::new(tmp.path()).unwrap();
    let entry = mem2.get("k1").await.unwrap();
    assert!(entry.is_some());
    assert_eq!(entry.unwrap().content, "v1");
    mem2.store("k2", "v2", MemoryCategory::Daily, None).await.unwrap();
    assert_eq!(mem2.count().await.unwrap(), 2);
}

#[tokio::test]
async fn schema_triple_open() {
    let tmp = TempDir::new().unwrap();
    let _m1 = SqliteMemory::new(tmp.path()).unwrap();
    let _m2 = SqliteMemory::new(tmp.path()).unwrap();
    let m3 = SqliteMemory::new(tmp.path()).unwrap();
    assert!(m3.health_check().await);
}
