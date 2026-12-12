use super::*;
use crate::memory::MemoryCategory;

#[tokio::test]
async fn sqlite_recall_keyword() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("a", "Rust is fast and safe", MemoryCategory::Core, None).await.unwrap();
    mem.store("b", "Python is interpreted", MemoryCategory::Core, None).await.unwrap();
    mem.store("c", "Rust has zero-cost abstractions", MemoryCategory::Core, None).await.unwrap();

    let results = mem.recall("Rust", 10, None).await.unwrap();
    assert_eq!(results.len(), 2);
    assert!(results.iter().all(|r| r.content.to_lowercase().contains("rust")));
}

#[tokio::test]
async fn sqlite_recall_multi_keyword() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("a", "Rust is fast", MemoryCategory::Core, None).await.unwrap();
    mem.store("b", "Rust is safe and fast", MemoryCategory::Core, None).await.unwrap();

    let results = mem.recall("fast safe", 10, None).await.unwrap();
    assert!(!results.is_empty());
    assert!(results[0].content.contains("safe") && results[0].content.contains("fast"));
}

#[tokio::test]
async fn sqlite_recall_no_match() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("a", "Rust rocks", MemoryCategory::Core, None).await.unwrap();
    let results = mem.recall("javascript", 10, None).await.unwrap();
    assert!(results.is_empty());
}

#[tokio::test]
async fn fts5_bm25_ranking() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("a", "Rust is a systems programming language", MemoryCategory::Core, None)
        .await
        .unwrap();
    mem.store("b", "Python is great for scripting", MemoryCategory::Core, None).await.unwrap();
    mem.store("c", "Rust and Rust and Rust everywhere", MemoryCategory::Core, None).await.unwrap();

    let results = mem.recall("Rust", 10, None).await.unwrap();
    assert!(results.len() >= 2);
    for r in &results {
        assert!(r.content.to_lowercase().contains("rust"), "Expected 'rust' in: {}", r.content);
    }
}

#[tokio::test]
async fn fts5_multi_word_query() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("a", "The quick brown fox jumps", MemoryCategory::Core, None).await.unwrap();
    mem.store("b", "A lazy dog sleeps", MemoryCategory::Core, None).await.unwrap();
    mem.store("c", "The quick dog runs fast", MemoryCategory::Core, None).await.unwrap();

    let results = mem.recall("quick dog", 10, None).await.unwrap();
    assert!(!results.is_empty());
    assert!(results[0].content.contains("quick"));
}

#[tokio::test]
async fn recall_empty_query_returns_empty() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("a", "data", MemoryCategory::Core, None).await.unwrap();
    let results = mem.recall("", 10, None).await.unwrap();
    assert!(results.is_empty());
}

#[tokio::test]
async fn recall_whitespace_query_returns_empty() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("a", "data", MemoryCategory::Core, None).await.unwrap();
    let results = mem.recall("   ", 10, None).await.unwrap();
    assert!(results.is_empty());
}

#[tokio::test]
async fn recall_respects_limit() {
    let (_tmp, mem) = temp_sqlite();
    for i in 0..20 {
        mem.store(
            &format!("k{i}"),
            &format!("common keyword item {i}"),
            MemoryCategory::Core,
            None,
        )
        .await
        .unwrap();
    }

    let results = mem.recall("common keyword", 5, None).await.unwrap();
    assert!(results.len() <= 5);
}

#[tokio::test]
async fn recall_results_have_scores() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("s1", "scored result test", MemoryCategory::Core, None).await.unwrap();

    let results = mem.recall("scored", 10, None).await.unwrap();
    assert!(!results.is_empty());
    for r in &results {
        assert!(r.score.is_some(), "Expected score on result: {:?}", r.key);
    }
}

#[tokio::test]
async fn recall_with_quotes_in_query() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("q1", "He said hello world", MemoryCategory::Core, None).await.unwrap();
    let results = mem.recall("\"hello\"", 10, None).await.unwrap();
    assert!(results.len() <= 10);
}

#[tokio::test]
async fn recall_with_asterisk_in_query() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("a1", "wildcard test content", MemoryCategory::Core, None).await.unwrap();
    let results = mem.recall("wild*", 10, None).await.unwrap();
    assert!(results.len() <= 10);
}

#[tokio::test]
async fn recall_with_parentheses_in_query() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("p1", "function call test", MemoryCategory::Core, None).await.unwrap();
    let results = mem.recall("function()", 10, None).await.unwrap();
    assert!(results.len() <= 10);
}

#[tokio::test]
async fn recall_with_sql_injection_attempt() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("safe", "normal content", MemoryCategory::Core, None).await.unwrap();
    let results = mem.recall("'; DROP TABLE memories; --", 10, None).await.unwrap();
    assert!(results.len() <= 10);
    assert_eq!(mem.count().await.unwrap(), 1);
}

#[tokio::test]
async fn recall_single_character_query() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("a", "x marks the spot", MemoryCategory::Core, None).await.unwrap();
    let results = mem.recall("x", 10, None).await.unwrap();
    assert!(results.len() <= 10);
}

#[tokio::test]
async fn recall_limit_zero() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("a", "some content", MemoryCategory::Core, None).await.unwrap();
    let results = mem.recall("some", 0, None).await.unwrap();
    assert!(results.is_empty());
}

#[tokio::test]
async fn recall_limit_one() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("a", "matching content alpha", MemoryCategory::Core, None).await.unwrap();
    mem.store("b", "matching content beta", MemoryCategory::Core, None).await.unwrap();
    let results = mem.recall("matching content", 1, None).await.unwrap();
    assert_eq!(results.len(), 1);
}

#[tokio::test]
async fn recall_matches_by_key_not_just_content() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("rust_preferences", "User likes systems programming", MemoryCategory::Core, None)
        .await
        .unwrap();
    let results = mem.recall("rust", 10, None).await.unwrap();
    assert!(!results.is_empty(), "Should match by key");
}

#[tokio::test]
async fn recall_unicode_query() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("jp", "日本語のテスト", MemoryCategory::Core, None).await.unwrap();
    let results = mem.recall("日本語", 10, None).await.unwrap();
    assert!(!results.is_empty());
}
