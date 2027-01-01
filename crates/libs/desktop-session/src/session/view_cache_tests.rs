use super::view_cache::{SessionOpenUiCommit, SessionViewCache as GenericCache, SessionViewCacheEvictionReason, SessionViewCacheInsertResult, ViewSnapshot};
use session_ui_types::{ChatMessage, ChatRole};
struct Snapshot(Vec<ChatMessage>);
impl Snapshot { fn chat(&self) -> &[ChatMessage] { &self.0 } }
impl ViewSnapshot for Snapshot {
    fn estimated_bytes(&self) -> usize { self.0.iter().map(|m| m.content.len() + std::mem::size_of::<ChatMessage>()).sum() }
    fn content_signature(&self) -> u64 { 0 }
}
type SessionViewCache = GenericCache<Snapshot>;
fn snapshot_with_message(content: String) -> Snapshot {
    Snapshot(vec![ChatMessage {role: ChatRole::Assistant, content, model: None, think_timing: Vec::new(), processing_timing: None}])
}
#[test]
fn snapshot_size_is_measured_only_on_insert() {
    struct Measured<'a>(&'a std::cell::Cell<usize>);
    impl ViewSnapshot for Measured<'_> {
        fn estimated_bytes(&self) -> usize {
            self.0.set(self.0.get() + 1);
            10
        }

        fn content_signature(&self) -> u64 {
            0
        }
    }

    let calls = std::cell::Cell::new(0);
    let mut cache = GenericCache::new();
    for id in ["a", "a", "b", "c", "d"] {
        let _ = cache.insert(id.to_owned(), Measured(&calls));
    }
    assert!(!cache.contains("a"));
    assert!(cache.take("b").is_some());
    assert!(cache.invalidate_if_content_changed("c", 1));
    assert_eq!(calls.get(), 5);
}

#[test]
fn session_view_cache_evicts_lru_after_three_entries() {
    let mut cache = SessionViewCache::new();
    for session_id in ["a", "b", "c"] {
        let result =
            cache.insert(session_id.to_owned(), snapshot_with_message(session_id.to_owned()));
        assert!(matches!(result, SessionViewCacheInsertResult::Inserted { .. }));
    }
    assert!(cache.get("a").is_some());

    let result = cache.insert("d".to_owned(), snapshot_with_message("d".to_owned()));
    assert!(matches!(
        result,
        SessionViewCacheInsertResult::Inserted { ref evicted_session_ids }
            if evicted_session_ids == &["b"]
    ));
    assert!(cache.contains("a"));
    assert!(!cache.contains("b"));
    assert!(cache.contains("c"));
    assert!(cache.contains("d"));
}

#[test]
fn session_view_cache_rejects_snapshot_over_32_mib() {
    let mut cache = SessionViewCache::new();
    let retained = snapshot_with_message("retained".to_owned());
    assert!(matches!(
        cache.insert("retained".to_owned(), retained),
        SessionViewCacheInsertResult::Inserted { .. }
    ));

    let oversized = snapshot_with_message("x".repeat(32 * 1024 * 1024 + 1));
    let result = cache.insert("oversized".to_owned(), oversized);
    let SessionViewCacheInsertResult::RejectedOverCapacity { snapshot, estimated_bytes } = result
    else {
        panic!("oversized snapshot should be rejected");
    };

    assert!(estimated_bytes > 32 * 1024 * 1024);
    assert_eq!(snapshot.chat()[0].content.len(), 32 * 1024 * 1024 + 1);
    assert_eq!(cache.len(), 1);
    assert!(cache.contains("retained"));
    assert!(!cache.contains("oversized"));
}

#[test]
fn session_open_trace_distinguishes_hot_and_cold_paths() {
    let mut cache = SessionViewCache::new();
    let hot_generation = cache.begin_open("hot");
    let hot = cache
        .record_open_commit(
            "hot",
            hot_generation,
            SessionOpenUiCommit::HotRestore,
            12,
            web_time::Duration::ZERO,
            true,
        )
        .expect("hot restore should complete its trace");
    let cold_generation = cache.begin_open("cold");
    let cold = cache
        .record_open_commit(
            "cold",
            cold_generation,
            SessionOpenUiCommit::PreparedHistory,
            12,
            web_time::Duration::ZERO,
            true,
        )
        .expect("cold commit should complete its trace");

    assert_eq!(hot.source(), "view_cache");
    assert!(hot.cache_hit());
    assert_eq!(cold.source(), "remote_history");
    assert!(!cold.cache_hit());
}

#[test]
fn session_open_emits_single_ui_commit_summary() {
    let mut cache = SessionViewCache::new();
    let generation = cache.begin_open("session");
    assert!(
        cache
            .record_open_commit(
                "session",
                generation,
                SessionOpenUiCommit::PreparedHistory,
                4,
                web_time::Duration::ZERO,
                false,
            )
            .is_none()
    );

    let summary = cache
        .record_open_commit(
            "session",
            generation,
            SessionOpenUiCommit::SameContentRefresh,
            4,
            web_time::Duration::ZERO,
            true,
        )
        .expect("remote refresh should finalize the single summary");

    assert_eq!(summary.source(), "ui_store_then_remote_history");
    assert_eq!(summary.ui_commit_count(), 1);
}

#[test]
fn view_cache_eviction_trace_contains_reason_without_content() {
    let mut cache = SessionViewCache::new();
    for session_id in ["a", "b", "c"] {
        let _ = cache.insert(
            session_id.to_owned(),
            snapshot_with_message(format!("private message for {session_id}")),
        );
    }
    let _ =
        cache.insert("d".to_owned(), snapshot_with_message("another private message".to_owned()));
    let generation = cache.begin_open("opened");
    let summary = cache
        .record_open_commit(
            "opened",
            generation,
            SessionOpenUiCommit::HotRestore,
            1,
            web_time::Duration::ZERO,
            true,
        )
        .expect("hot restore should emit a summary");

    assert_eq!(summary.eviction_reason(), SessionViewCacheEvictionReason::EntryLimit);
    assert!(!format!("{summary:?}").contains("private message"));
}
