use super::*;
use crate::memory::MemoryCategory;

#[tokio::test]
async fn store_and_recall_with_session_id() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("k1", "session A fact", MemoryCategory::Core, Some("sess-a")).await.unwrap();
    mem.store("k2", "session B fact", MemoryCategory::Core, Some("sess-b")).await.unwrap();
    mem.store("k3", "no session fact", MemoryCategory::Core, None).await.unwrap();

    let results = mem.recall("fact", 10, Some("sess-a")).await.unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].key, "k1");
    assert_eq!(results[0].session_id.as_deref(), Some("sess-a"));
}

#[tokio::test]
async fn recall_no_session_filter_returns_all() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("k1", "alpha fact", MemoryCategory::Core, Some("sess-a")).await.unwrap();
    mem.store("k2", "beta fact", MemoryCategory::Core, Some("sess-b")).await.unwrap();
    mem.store("k3", "gamma fact", MemoryCategory::Core, None).await.unwrap();

    let results = mem.recall("fact", 10, None).await.unwrap();
    assert_eq!(results.len(), 3);
}

#[tokio::test]
async fn cross_session_recall_isolation() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("secret", "session A secret data", MemoryCategory::Core, Some("sess-a"))
        .await
        .unwrap();

    let results = mem.recall("secret", 10, Some("sess-b")).await.unwrap();
    assert!(results.is_empty());

    let results = mem.recall("secret", 10, Some("sess-a")).await.unwrap();
    assert_eq!(results.len(), 1);
}

#[tokio::test]
async fn list_with_session_filter() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("k1", "a1", MemoryCategory::Core, Some("sess-a")).await.unwrap();
    mem.store("k2", "a2", MemoryCategory::Conversation, Some("sess-a")).await.unwrap();
    mem.store("k3", "b1", MemoryCategory::Core, Some("sess-b")).await.unwrap();
    mem.store("k4", "none1", MemoryCategory::Core, None).await.unwrap();

    let results = mem.list(None, Some("sess-a")).await.unwrap();
    assert_eq!(results.len(), 2);
    assert!(results.iter().all(|e| e.session_id.as_deref() == Some("sess-a")));

    let results = mem.list(Some(&MemoryCategory::Core), Some("sess-a")).await.unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].key, "k1");
}

#[tokio::test]
async fn schema_migration_idempotent_on_reopen() {
    let tmp = TempDir::new().unwrap();

    {
        let mem = SqliteMemory::new(tmp.path()).unwrap();
        mem.store("k1", "before reopen", MemoryCategory::Core, Some("sess-x")).await.unwrap();
    }

    {
        let mem = SqliteMemory::new(tmp.path()).unwrap();
        let results = mem.recall("reopen", 10, Some("sess-x")).await.unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].key, "k1");
        assert_eq!(results[0].session_id.as_deref(), Some("sess-x"));
    }
}
