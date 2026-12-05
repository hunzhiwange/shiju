//! 幂等性键的重复拒绝、容量淘汰、TTL 与并发测试。

use super::*;
use std::sync::Arc;

/// 测试幂等性存储拒绝重复键
#[test]
fn idempotency_store_rejects_duplicate_key() {
    let store = IdempotencyStore::new(Duration::from_secs(30), 10);
    assert!(store.record_if_new("req-1"));
    assert!(!store.record_if_new("req-1"));
    assert!(store.record_if_new("req-2"));
}

/// 容量满时淘汰最早插入的键；短暂延时确保插入时间可区分。
#[test]
fn idempotency_store_bounded_cardinality_evicts_oldest_key() {
    let store = IdempotencyStore::new(Duration::from_secs(300), 2);
    assert!(store.record_if_new("k1"));
    // 短暂延时确保时间戳不同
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

/// 测试幂等性存储接受不同的键
#[test]
fn idempotency_store_allows_different_keys() {
    let store = IdempotencyStore::new(Duration::from_secs(60), 100);
    assert!(store.record_if_new("key-a"));
    assert!(store.record_if_new("key-b"));
    assert!(store.record_if_new("key-c"));
    assert!(store.record_if_new("key-d"));
}

/// 测试最大键数参数被下限约束为 1
#[test]
fn idempotency_store_max_keys_clamped_to_one() {
    let store = IdempotencyStore::new(Duration::from_secs(60), 0);
    assert!(store.record_if_new("only-key"));
    assert!(!store.record_if_new("only-key"));
}

/// 测试快速连续的重复请求被拒绝
#[test]
fn idempotency_store_rapid_duplicate_rejected() {
    let store = IdempotencyStore::new(Duration::from_secs(300), 100);
    assert!(store.record_if_new("rapid"));
    assert!(!store.record_if_new("rapid"));
}

/// 测试 TTL 过期后键可被重新记录
#[test]
fn idempotency_store_accepts_after_ttl_expires() {
    let store = IdempotencyStore::new(Duration::from_millis(1), 100);
    assert!(store.record_if_new("ttl-key"));
    // 等待超过 TTL 时间
    std::thread::sleep(Duration::from_millis(10));
    // TTL 过期后，相同键可被重新记录
    assert!(store.record_if_new("ttl-key"));
}

/// 测试淘汰策略保留最新的键
#[test]
fn idempotency_store_eviction_preserves_newest() {
    let store = IdempotencyStore::new(Duration::from_secs(300), 1);
    assert!(store.record_if_new("old-key"));
    // 确保时间戳差异
    std::thread::sleep(Duration::from_millis(2));
    assert!(store.record_if_new("new-key"));

    let keys = store.keys.lock();
    assert_eq!(keys.len(), 1);
    assert!(!keys.contains_key("old-key"));
    assert!(keys.contains_key("new-key"));
}

/// 测试并发访问的安全性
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
