use super::*;
use std::sync::Arc;

#[test]
fn idempotency_store_rejects_duplicate_key() {
    let store = IdempotencyStore::new(Duration::from_secs(30), 10);
    assert!(store.record_if_new("req-1"));
    assert!(!store.record_if_new("req-1"));
    assert!(store.record_if_new("req-2"));
}

#[test]
fn idempotency_store_bounded_cardinality_evicts_oldest_key() {
    let store = IdempotencyStore::new(Duration::from_secs(300), 2);
    assert!(store.record_if_new("k1"));
    std::thread::sleep(Duration::from_millis(2));
    assert!(store.record_if_new("k2"));
    std::thread::sleep(Duration::from_millis(2));
    assert!(store.record_if_new("k3"));

    let keys = store.keys.lock();
    assert_eq!(keys.len(), 2);
    assert!(!keys.contains_key("k1"));
    assert!(keys.contains_key("k2"));
    assert!(keys.contains_key("k3"));
}

#[test]
fn idempotency_store_allows_different_keys() {
    let store = IdempotencyStore::new(Duration::from_secs(60), 100);
    assert!(store.record_if_new("key-a"));
    assert!(store.record_if_new("key-b"));
    assert!(store.record_if_new("key-c"));
    assert!(store.record_if_new("key-d"));
}

#[test]
fn idempotency_store_max_keys_clamped_to_one() {
    let store = IdempotencyStore::new(Duration::from_secs(60), 0);
    assert!(store.record_if_new("only-key"));
    assert!(!store.record_if_new("only-key"));
}

#[test]
fn idempotency_store_rapid_duplicate_rejected() {
    let store = IdempotencyStore::new(Duration::from_secs(300), 100);
    assert!(store.record_if_new("rapid"));
    assert!(!store.record_if_new("rapid"));
}

#[test]
fn idempotency_store_accepts_after_ttl_expires() {
    let store = IdempotencyStore::new(Duration::from_millis(1), 100);
    assert!(store.record_if_new("ttl-key"));
    std::thread::sleep(Duration::from_millis(10));
    assert!(store.record_if_new("ttl-key"));
}

#[test]
fn idempotency_store_eviction_preserves_newest() {
    let store = IdempotencyStore::new(Duration::from_secs(300), 1);
    assert!(store.record_if_new("old-key"));
    std::thread::sleep(Duration::from_millis(2));
    assert!(store.record_if_new("new-key"));

    let keys = store.keys.lock();
    assert_eq!(keys.len(), 1);
    assert!(!keys.contains_key("old-key"));
    assert!(keys.contains_key("new-key"));
}

#[test]
fn idempotency_store_concurrent_access_safe() {
    let store = Arc::new(IdempotencyStore::new(Duration::from_secs(300), 1000));
    let mut handles = Vec::new();

    for i in 0..10 {
        let store = store.clone();
        handles.push(std::thread::spawn(move || {
            for j in 0..100 {
                store.record_if_new(&format!("thread-{i}-key-{j}"));
            }
        }));
    }

    for handle in handles {
        handle.join().unwrap();
    }

    let keys = store.keys.lock();
    assert!(keys.len() <= 1000, "should respect max_keys");
}

#[test]
fn idempotency_store_sweeps_expired_entries_at_capacity_without_evicting_fresh_keys() {
    let store = IdempotencyStore::new(Duration::from_millis(20), 2);
    assert!(store.record_if_new("expired-1"));
    assert!(store.record_if_new("expired-2"));
    std::thread::sleep(Duration::from_millis(30));

    // Capacity reached: batched sweep purges both expired entries instead of evicting fresh keys.
    assert!(store.record_if_new("fresh-1"));
    assert!(store.record_if_new("fresh-2"));
    assert!(!store.record_if_new("fresh-1"));
    assert!(!store.record_if_new("fresh-2"));

    let keys = store.keys.lock();
    assert_eq!(keys.len(), 2);
    assert!(keys.contains_key("fresh-1"));
    assert!(keys.contains_key("fresh-2"));
}
