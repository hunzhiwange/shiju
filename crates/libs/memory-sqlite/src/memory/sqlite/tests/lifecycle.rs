use super::*;
use crate::memory::MemoryCategory;
use crate::memory::embeddings;

#[test]
fn open_with_timeout_succeeds_when_fast() {
    let tmp = TempDir::new().unwrap();
    let embedder = Arc::new(embeddings::NoopEmbedding);
    let mem = SqliteMemory::with_embedder(tmp.path(), embedder, 0.7, 0.3, 1000, Some(5));
    assert!(mem.is_ok(), "open with 5s timeout should succeed on fast path");
    assert_eq!(mem.unwrap().name(), "sqlite");
}

#[tokio::test]
async fn open_with_timeout_store_recall_unchanged() {
    let tmp = TempDir::new().unwrap();
    let mem = SqliteMemory::with_embedder(
        tmp.path(),
        Arc::new(embeddings::NoopEmbedding),
        0.7,
        0.3,
        1000,
        Some(2),
    )
    .unwrap();
    mem.store("timeout_key", "value with timeout", MemoryCategory::Core, None).await.unwrap();
    let entry = mem.get("timeout_key").await.unwrap().unwrap();
    assert_eq!(entry.content, "value with timeout");
}

#[test]
fn with_embedder_noop() {
    let tmp = TempDir::new().unwrap();
    let embedder = Arc::new(embeddings::NoopEmbedding);
    let mem = SqliteMemory::with_embedder(tmp.path(), embedder, 0.7, 0.3, 1000, None);
    assert!(mem.is_ok());
    assert_eq!(mem.unwrap().name(), "sqlite");
}

#[tokio::test]
async fn reindex_rebuilds_fts() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("r1", "reindex test alpha", MemoryCategory::Core, None).await.unwrap();
    mem.store("r2", "reindex test beta", MemoryCategory::Core, None).await.unwrap();

    let count = mem.reindex().await.unwrap();
    assert_eq!(count, 0);

    let results = mem.recall("reindex", 10, None).await.unwrap();
    assert_eq!(results.len(), 2);
}

#[tokio::test]
async fn reindex_empty_db() {
    let (_tmp, mem) = temp_sqlite();
    let count = mem.reindex().await.unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn reindex_twice_is_safe() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("r1", "reindex data", MemoryCategory::Core, None).await.unwrap();
    mem.reindex().await.unwrap();
    let count = mem.reindex().await.unwrap();
    assert_eq!(count, 0);
    let results = mem.recall("reindex", 10, None).await.unwrap();
    assert_eq!(results.len(), 1);
}

#[tokio::test]
async fn sqlite_reindex_preserves_data() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("a", "Rust is fast", MemoryCategory::Core, None).await.unwrap();
    mem.store("b", "Python is interpreted", MemoryCategory::Core, None).await.unwrap();

    mem.reindex().await.unwrap();

    let count = mem.count().await.unwrap();
    assert_eq!(count, 2, "reindex must preserve all entries");

    let entry = mem.get("a").await.unwrap();
    assert!(entry.is_some());
    assert_eq!(entry.unwrap().content, "Rust is fast");
}

#[tokio::test]
async fn sqlite_reindex_idempotent() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("x", "test data", MemoryCategory::Core, None).await.unwrap();

    mem.reindex().await.unwrap();
    mem.reindex().await.unwrap();
    mem.reindex().await.unwrap();

    assert_eq!(mem.count().await.unwrap(), 1);
}

#[test]
fn content_hash_deterministic() {
    let h1 = SqliteMemory::content_hash("hello world");
    let h2 = SqliteMemory::content_hash("hello world");
    assert_eq!(h1, h2);
}

#[test]
fn content_hash_different_inputs() {
    let h1 = SqliteMemory::content_hash("hello");
    let h2 = SqliteMemory::content_hash("world");
    assert_ne!(h1, h2);
}

#[test]
fn content_hash_empty_string() {
    let h = SqliteMemory::content_hash("");
    assert!(!h.is_empty());
    assert_eq!(h.len(), 16);
}

#[test]
fn content_hash_unicode() {
    let h1 = SqliteMemory::content_hash("🦀");
    let h2 = SqliteMemory::content_hash("🦀");
    assert_eq!(h1, h2);
    let h3 = SqliteMemory::content_hash("🚀");
    assert_ne!(h1, h3);
}

#[test]
fn content_hash_long_input() {
    let long = "a".repeat(1_000_000);
    let h = SqliteMemory::content_hash(&long);
    assert_eq!(h.len(), 16);
}

#[test]
fn category_roundtrip_custom_with_spaces() {
    let cat = MemoryCategory::Custom("my custom category".into());
    let s = SqliteMemory::category_to_str(&cat);
    assert_eq!(s, "my custom category");
    let back = SqliteMemory::str_to_category(&s);
    assert_eq!(back, cat);
}

#[test]
fn category_roundtrip_empty_custom() {
    let cat = MemoryCategory::Custom(String::new());
    let s = SqliteMemory::category_to_str(&cat);
    assert_eq!(s, "");
    let back = SqliteMemory::str_to_category(&s);
    assert_eq!(back, MemoryCategory::Custom(String::new()));
}
