use super::*;
use tempfile::TempDir;

struct TestWorkspace {
    workspace: TempDir,
    storage: PathBuf,
}

impl TestWorkspace {
    fn new() -> Self {
        let workspace = TempDir::new().unwrap();
        let storage = paths::workspace_data_dir(workspace.path()).unwrap();
        assert!(!storage.exists(), "fixture must own a fresh workspace data directory");
        std::fs::create_dir_all(&storage).unwrap();
        Self { workspace, storage }
    }

    fn path(&self) -> &Path {
        self.workspace.path()
    }
}

impl Drop for TestWorkspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.storage);
    }
}

fn temp_cache(ttl_minutes: u32) -> (TestWorkspace, ResponseCache) {
    let tmp = TestWorkspace::new();
    let cache = ResponseCache::new(tmp.path(), ttl_minutes, 1000).unwrap();
    (tmp, cache)
}

#[test]
fn response_cache_uses_user_scoped_data_dir() {
    let workspace = TestWorkspace::new();
    let storage = paths::workspace_data_dir(workspace.path()).unwrap();

    let _cache = ResponseCache::new(workspace.path(), 60, 1000).unwrap();

    assert!(!workspace.path().join("memory").join("response_cache.db").exists());
    assert!(storage.join("memory").join("response_cache.db").exists());
}

#[test]
fn cache_key_deterministic() {
    let k1 = ResponseCache::cache_key("gpt-4", Some("sys"), "hello");
    let k2 = ResponseCache::cache_key("gpt-4", Some("sys"), "hello");
    assert_eq!(k1, k2);
    assert_eq!(k1.len(), 64);
}

#[test]
fn cache_key_varies_by_model() {
    let k1 = ResponseCache::cache_key("gpt-4", None, "hello");
    let k2 = ResponseCache::cache_key("claude-3", None, "hello");
    assert_ne!(k1, k2);
}

#[test]
fn cache_key_varies_by_system_prompt() {
    let k1 = ResponseCache::cache_key("gpt-4", Some("You are helpful"), "hello");
    let k2 = ResponseCache::cache_key("gpt-4", Some("You are rude"), "hello");
    assert_ne!(k1, k2);
}

#[test]
fn cache_key_varies_by_prompt() {
    let k1 = ResponseCache::cache_key("gpt-4", None, "hello");
    let k2 = ResponseCache::cache_key("gpt-4", None, "goodbye");
    assert_ne!(k1, k2);
}

#[test]
fn put_and_get() {
    let (_tmp, cache) = temp_cache(60);
    let key = ResponseCache::cache_key("gpt-4", None, "What is Rust?");

    cache.put(&key, "gpt-4", "Rust is a systems programming language.", 25).unwrap();

    let result = cache.get(&key).unwrap();
    assert_eq!(result.as_deref(), Some("Rust is a systems programming language."));
}

#[test]
fn miss_returns_none() {
    let (_tmp, cache) = temp_cache(60);
    let result = cache.get("nonexistent_key").unwrap();
    assert!(result.is_none());
}

#[test]
fn expired_entry_returns_none() {
    let (_tmp, cache) = temp_cache(0);
    let key = ResponseCache::cache_key("gpt-4", None, "test");

    cache.put(&key, "gpt-4", "response", 10).unwrap();

    let result = cache.get(&key).unwrap();
    assert!(result.is_none());
}

#[test]
fn hit_count_incremented() {
    let (_tmp, cache) = temp_cache(60);
    let key = ResponseCache::cache_key("gpt-4", None, "hello");

    cache.put(&key, "gpt-4", "Hi!", 5).unwrap();

    for _ in 0..3 {
        let _ = cache.get(&key).unwrap();
    }

    let (_, total_hits, _) = cache.stats().unwrap();
    assert_eq!(total_hits, 3);
}

#[test]
fn tokens_saved_calculated() {
    let (_tmp, cache) = temp_cache(60);
    let key = ResponseCache::cache_key("gpt-4", None, "explain rust");

    cache.put(&key, "gpt-4", "Rust is...", 100).unwrap();

    for _ in 0..5 {
        let _ = cache.get(&key).unwrap();
    }

    let (_, _, tokens_saved) = cache.stats().unwrap();
    assert_eq!(tokens_saved, 500);
}

#[test]
fn lru_eviction() {
    let tmp = TestWorkspace::new();
    let cache = ResponseCache::new(tmp.path(), 60, 3).unwrap();

    for i in 0..5 {
        let key = ResponseCache::cache_key("gpt-4", None, &format!("prompt {i}"));
        cache.put(&key, "gpt-4", &format!("response {i}"), 10).unwrap();
    }

    let (count, _, _) = cache.stats().unwrap();
    assert!(count <= 3, "淘汰后应最多有 3 个条目");
}

#[test]
fn clear_wipes_all() {
    let (_tmp, cache) = temp_cache(60);

    for i in 0..10 {
        let key = ResponseCache::cache_key("gpt-4", None, &format!("prompt {i}"));
        cache.put(&key, "gpt-4", &format!("response {i}"), 10).unwrap();
    }

    let cleared = cache.clear().unwrap();
    assert_eq!(cleared, 10);

    let (count, _, _) = cache.stats().unwrap();
    assert_eq!(count, 0);
}

#[test]
fn stats_empty_cache() {
    let (_tmp, cache) = temp_cache(60);
    let (count, hits, tokens) = cache.stats().unwrap();
    assert_eq!(count, 0);
    assert_eq!(hits, 0);
    assert_eq!(tokens, 0);
}

#[test]
fn overwrite_same_key() {
    let (_tmp, cache) = temp_cache(60);
    let key = ResponseCache::cache_key("gpt-4", None, "question");

    cache.put(&key, "gpt-4", "answer v1", 20).unwrap();
    cache.put(&key, "gpt-4", "answer v2", 25).unwrap();

    let result = cache.get(&key).unwrap();
    assert_eq!(result.as_deref(), Some("answer v2"));

    let (count, _, _) = cache.stats().unwrap();
    assert_eq!(count, 1);
}

#[test]
fn unicode_prompt_handling() {
    let (_tmp, cache) = temp_cache(60);
    let key = ResponseCache::cache_key("gpt-4", None, "日本語のテスト 🦀");

    cache.put(&key, "gpt-4", "はい、Rustは素晴らしい", 30).unwrap();

    let result = cache.get(&key).unwrap();
    assert_eq!(result.as_deref(), Some("はい、Rustは素晴らしい"));
}

#[test]
fn lru_eviction_keeps_most_recent() {
    let tmp = TestWorkspace::new();
    let cache = ResponseCache::new(tmp.path(), 60, 3).unwrap();

    for i in 0..3 {
        let key = ResponseCache::cache_key("gpt-4", None, &format!("prompt {i}"));
        cache.put(&key, "gpt-4", &format!("response {i}"), 10).unwrap();
    }

    let key0 = ResponseCache::cache_key("gpt-4", None, "prompt 0");
    let _ = cache.get(&key0).unwrap();

    let key3 = ResponseCache::cache_key("gpt-4", None, "prompt 3");
    cache.put(&key3, "gpt-4", "response 3", 10).unwrap();

    let (count, _, _) = cache.stats().unwrap();
    assert!(count <= 3, "缓存条目数不得超过 max_entries");

    let entry0 = cache.get(&key0).unwrap();
    assert!(entry0.is_some(), "最近访问的条目应在 LRU 淘汰中存活");
}

#[test]
fn cache_handles_zero_max_entries() {
    let tmp = TestWorkspace::new();
    let cache = ResponseCache::new(tmp.path(), 60, 0).unwrap();

    let key = ResponseCache::cache_key("gpt-4", None, "test");
    cache.put(&key, "gpt-4", "response", 10).unwrap();

    let (count, _, _) = cache.stats().unwrap();
    assert_eq!(count, 0, "max_entries=0 的缓存应淘汰所有条目");
}

#[test]
fn zero_ttl_does_not_retain_new_entries() {
    let (_tmp, cache) = temp_cache(0);

    cache.put("key", "gpt-4", "response", 10).unwrap();

    assert!(cache.get("key").unwrap().is_none());
    assert_eq!(cache.stats().unwrap(), (0, 0, 0));
}

#[test]
fn cache_concurrent_reads_no_panic() {
    let tmp = TestWorkspace::new();
    let cache = std::sync::Arc::new(ResponseCache::new(tmp.path(), 60, 100).unwrap());

    let key = ResponseCache::cache_key("gpt-4", None, "concurrent");
    cache.put(&key, "gpt-4", "response", 10).unwrap();

    let mut handles = Vec::new();
    for _ in 0..10 {
        let cache = std::sync::Arc::clone(&cache);
        let key = key.clone();
        handles.push(std::thread::spawn(move || {
            let _ = cache.get(&key).unwrap();
        }));
    }

    for handle in handles {
        handle.join().unwrap();
    }

    let (_, hits, _) = cache.stats().unwrap();
    assert_eq!(hits, 10, "所有并发读取都应计入命中");
}

#[test]
fn cache_key_none_and_empty_system_prompt_are_equivalent() {
    let without_system = ResponseCache::cache_key("gpt-4", None, "hello");
    let empty_system = ResponseCache::cache_key("gpt-4", Some(""), "hello");

    assert_eq!(without_system, empty_system);
}

#[test]
fn put_cleans_expired_entries() {
    let (_tmp, cache) = temp_cache(60);
    let old_key = ResponseCache::cache_key("gpt-4", None, "old");
    let new_key = ResponseCache::cache_key("gpt-4", None, "new");
    let old_time = (Local::now() - Duration::minutes(120)).to_rfc3339();

    {
        let conn = cache.conn.lock();
        conn.execute(
            "INSERT INTO response_cache
             (prompt_hash, model, response, token_count, created_at, accessed_at, hit_count)
             VALUES (?1, 'gpt-4', 'old response', 5, ?2, ?3, 0)",
            params![old_key, old_time, old_time],
        )
        .unwrap();
    }

    cache.put(&new_key, "gpt-4", "new response", 10).unwrap();

    assert!(cache.get(&old_key).unwrap().is_none());
    assert_eq!(cache.get(&new_key).unwrap().as_deref(), Some("new response"));
    assert_eq!(cache.stats().unwrap().0, 1);
}

#[test]
fn clear_empty_cache_reports_zero() {
    let (_tmp, cache) = temp_cache(60);

    assert_eq!(cache.clear().unwrap(), 0);
}

#[test]
fn new_initializes_expected_schema_and_indexes() {
    let (_tmp, cache) = temp_cache(60);
    let conn = cache.conn.lock();

    let table_sql: String = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'response_cache'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(table_sql.contains("prompt_hash TEXT PRIMARY KEY"));
    assert!(table_sql.contains("hit_count"));

    let index_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'index' AND name IN ('idx_rc_accessed', 'idx_rc_created')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(index_count, 2);
}

#[test]
fn new_errors_when_memory_path_is_file() {
    let workspace = TestWorkspace::new();
    let storage = paths::workspace_data_dir(workspace.path()).unwrap();
    std::fs::create_dir_all(&storage).unwrap();
    std::fs::write(storage.join("memory"), b"not a directory").unwrap();

    assert!(ResponseCache::new(workspace.path(), 60, 1000).is_err());
}

#[test]
fn new_errors_when_database_path_is_directory() {
    let workspace = TestWorkspace::new();
    let storage = paths::workspace_data_dir(workspace.path()).unwrap();
    let db_path = storage.join("memory").join("response_cache.db");
    std::fs::create_dir_all(&db_path).unwrap();

    assert!(ResponseCache::new(workspace.path(), 60, 1000).is_err());
}

#[test]
fn new_errors_when_existing_schema_cannot_be_indexed() {
    let workspace = TestWorkspace::new();
    let storage = paths::workspace_data_dir(workspace.path()).unwrap();
    let db_dir = storage.join("memory");
    std::fs::create_dir_all(&db_dir).unwrap();

    let conn = Connection::open(db_dir.join("response_cache.db")).unwrap();
    conn.execute("CREATE TABLE response_cache (prompt_hash TEXT PRIMARY KEY)", []).unwrap();
    drop(conn);

    assert!(ResponseCache::new(workspace.path(), 60, 1000).is_err());
}

#[test]
fn operations_return_errors_when_table_is_missing() {
    let (_tmp, cache) = temp_cache(60);

    {
        let conn = cache.conn.lock();
        conn.execute("DROP TABLE response_cache", []).unwrap();
    }

    assert!(cache.get("missing").is_err());
    assert!(cache.put("key", "gpt-4", "response", 10).is_err());
    assert!(cache.stats().is_err());
    assert!(cache.clear().is_err());
}
