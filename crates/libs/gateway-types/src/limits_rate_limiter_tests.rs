//! 滑动窗口限流的边界、清理、隔离与并发测试。

use super::*;
use std::sync::Arc;
use std::time::Instant;

/// 测试网关限流器在达到配对限制后阻止请求
#[test]
fn gateway_rate_limiter_blocks_after_limit() {
    let limiter = GatewayRateLimiter::new(2, 2, 100);
    assert!(limiter.allow_pair("127.0.0.1"));
    assert!(limiter.allow_pair("127.0.0.1"));
    assert!(!limiter.allow_pair("127.0.0.1"));
}

/// 测试限流器的陈旧条目自动清理机制
#[test]
fn rate_limiter_sweep_removes_stale_entries() {
    let limiter = SlidingWindowRateLimiter::new(10, Duration::from_secs(60), 100);

    assert!(limiter.allow("ip-1"));
    assert!(limiter.allow("ip-2"));
    assert!(limiter.allow("ip-3"));

    {
        let guard = limiter.requests.lock();
        assert_eq!(guard.0.len(), 3);
    }

    // 通过回退 last_sweep 时间戳强制触发清理
    {
        let mut guard = limiter.requests.lock();
        guard.1 = Instant::now()
            .checked_sub(Duration::from_secs(RATE_LIMITER_SWEEP_INTERVAL_SECS + 1))
            .unwrap();
        // 清空 ip-2 和 ip-3 的时间戳以模拟陈旧条目
        guard.0.get_mut("ip-2").unwrap().clear();
        guard.0.get_mut("ip-3").unwrap().clear();
    }

    assert!(limiter.allow("ip-1"));

    {
        let guard = limiter.requests.lock();
        assert_eq!(guard.0.len(), 1, "陈旧条目应该已被清理");
        assert!(guard.0.contains_key("ip-1"));
    }
}

/// 测试限流限制为 0 时始终允许请求
#[test]
fn rate_limiter_zero_limit_always_allows() {
    let limiter = SlidingWindowRateLimiter::new(0, Duration::from_secs(60), 10);
    for _ in 0..100 {
        assert!(limiter.allow("any-key"));
    }
}

/// 测试限流器的边界基数限制和最旧键驱逐策略
#[test]
fn rate_limiter_bounded_cardinality_evicts_oldest_key() {
    let limiter = SlidingWindowRateLimiter::new(5, Duration::from_secs(60), 2);
    assert!(limiter.allow("ip-1"));
    assert!(limiter.allow("ip-2"));
    assert!(limiter.allow("ip-3"));

    let guard = limiter.requests.lock();
    assert_eq!(guard.0.len(), 2);
    assert!(guard.0.contains_key("ip-2"));
    assert!(guard.0.contains_key("ip-3"));
}

/// 测试滑动窗口过期后的请求恢复机制
#[test]
fn rate_limiter_allows_after_window_expires() {
    let window = Duration::from_millis(50);
    let limiter = SlidingWindowRateLimiter::new(2, window, 100);
    assert!(limiter.allow("ip-1"));
    assert!(limiter.allow("ip-1"));
    assert!(!limiter.allow("ip-1")); // 被阻止

    // 等待窗口过期
    std::thread::sleep(Duration::from_millis(60));

    assert!(limiter.allow("ip-1"));
}

/// 测试不同键的限流计数器相互独立
#[test]
fn rate_limiter_independent_keys_tracked_separately() {
    let limiter = SlidingWindowRateLimiter::new(2, Duration::from_secs(60), 100);
    assert!(limiter.allow("ip-1"));
    assert!(limiter.allow("ip-1"));
    assert!(!limiter.allow("ip-1")); // ip-1 被阻止

    assert!(limiter.allow("ip-2"));
    assert!(limiter.allow("ip-2"));
    assert!(!limiter.allow("ip-2")); // ip-2 现在也被阻止
}

/// 测试边界基数恰好等于最大键数量的场景
#[test]
fn rate_limiter_exact_boundary_at_max_keys() {
    let limiter = SlidingWindowRateLimiter::new(10, Duration::from_secs(60), 3);
    assert!(limiter.allow("ip-1"));
    assert!(limiter.allow("ip-2"));
    assert!(limiter.allow("ip-3"));
    assert!(limiter.allow("ip-4")); // 应该驱逐 ip-1

    let guard = limiter.requests.lock();
    assert_eq!(guard.0.len(), 3);
    assert!(!guard.0.contains_key("ip-1"), "ip-1 应该已被驱逐");
    assert!(guard.0.contains_key("ip-2"));
    assert!(guard.0.contains_key("ip-3"));
    assert!(guard.0.contains_key("ip-4"));
}

/// 测试网关限流器的配对和 webhook 限流相互独立
#[test]
fn gateway_rate_limiter_pair_and_webhook_are_independent() {
    let limiter = GatewayRateLimiter::new(2, 3, 100);

    assert!(limiter.allow_pair("ip-1"));
    assert!(limiter.allow_pair("ip-1"));
    assert!(!limiter.allow_pair("ip-1")); // 配对被阻止

    assert!(limiter.allow_webhook("ip-1"));
    assert!(limiter.allow_webhook("ip-1"));
    assert!(limiter.allow_webhook("ip-1"));
    assert!(!limiter.allow_webhook("ip-1")); // webhook 现在也被阻止
}

/// 测试最大键数量为 1 时的单一键限流行为
#[test]
fn rate_limiter_single_key_max_allows_one_request() {
    let limiter = SlidingWindowRateLimiter::new(5, Duration::from_secs(60), 1);
    assert!(limiter.allow("ip-1"));
    assert!(limiter.allow("ip-2")); // 驱逐 ip-1

    let guard = limiter.requests.lock();
    assert_eq!(guard.0.len(), 1);
    assert!(guard.0.contains_key("ip-2"));
    assert!(!guard.0.contains_key("ip-1"));
}

/// 测试限流器在多线程并发访问下的线程安全性
#[test]
fn rate_limiter_concurrent_access_safe() {
    let limiter = Arc::new(SlidingWindowRateLimiter::new(1000, Duration::from_secs(60), 1000));
    let mut handles = Vec::new();

    for i in 0..10 {
        let limiter = limiter.clone();
        handles.push(std::thread::spawn(move || {
            for j in 0..100 {
                limiter.allow(&format!("thread-{i}-req-{j}"));
            }
        }));
    }

    for handle in handles {
        handle.join().unwrap();
    }

    let guard = limiter.requests.lock();
    assert!(guard.0.len() <= 1000, "应遵守 max_keys 限制");
}

/// 测试突发流量后的冷却恢复机制
#[test]
fn rate_limiter_rapid_burst_then_cooldown() {
    let limiter = SlidingWindowRateLimiter::new(5, Duration::from_millis(50), 100);

    for _ in 0..5 {
        assert!(limiter.allow("burst-ip"));
    }
    assert!(!limiter.allow("burst-ip")); // 第 6 次应失败

    // 冷却
    std::thread::sleep(Duration::from_millis(60));

    assert!(limiter.allow("burst-ip"));
}
