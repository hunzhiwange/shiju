//! 网关滑动窗口限流与有界、带 TTL 的幂等性键存储。

use parking_lot::Mutex;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// 网关限流的滑动时间窗口大小（秒），默认 60 秒。
pub const RATE_LIMIT_WINDOW_SECS: u64 = 60;

/// 默认最多跟踪 10,000 个客户端键；满额时淘汰最近请求最早的键。
pub const RATE_LIMIT_MAX_KEYS_DEFAULT: usize = 10_000;

/// 默认最多保留 10,000 个幂等性键；满额时淘汰最早记录的键。
pub const IDEMPOTENCY_MAX_KEYS_DEFAULT: usize = 10_000;

/// 过期 IP 条目的扫描间隔（秒），避免每次请求都全量扫描。
pub const RATE_LIMITER_SWEEP_INTERVAL_SECS: u64 = 300;

/// 按客户端键独立计数的线程安全滑动窗口限流器。
#[derive(Debug)]
pub struct SlidingWindowRateLimiter {
    /// 时间窗口内允许的最大请求数
    limit_per_window: u32,
    /// 滑动时间窗口的持续时间
    window: Duration,
    /// 最大跟踪的客户端键数量
    max_keys: usize,
    /// 请求记录：每个客户端键对应的时间戳列表，以及上次清理时间
    pub(crate) requests: Mutex<(HashMap<String, Vec<Instant>>, Instant)>,
}

impl SlidingWindowRateLimiter {
    /// 创建限流器；`limit_per_window` 为 0 表示无限制，`max_keys` 至少为 1。
    pub fn new(limit_per_window: u32, window: Duration, max_keys: usize) -> Self {
        Self {
            limit_per_window,
            window,
            max_keys: max_keys.max(1),
            requests: Mutex::new((HashMap::new(), Instant::now())),
        }
    }

    /// 移除截止时间及之前的请求记录，并删除空键。
    fn prune_stale(requests: &mut HashMap<String, Vec<Instant>>, cutoff: Instant) {
        requests.retain(|_, timestamps| {
            timestamps.retain(|t| *t > cutoff);
            !timestamps.is_empty()
        });
    }

    /// 允许请求时记录时间戳，窗口内请求数已达限制时返回 `false`。
    /// 限制为 0 时始终允许；新键满额时先清理过期记录，再淘汰最近请求最早的键。
    pub fn allow(&self, key: &str) -> bool {
        if self.limit_per_window == 0 {
            return true;
        }

        let now = Instant::now();
        let cutoff = now.checked_sub(self.window).unwrap_or_else(Instant::now);

        let mut guard = self.requests.lock();
        let (requests, last_sweep) = &mut *guard;

        // 周期性清理：定期移除长时间无活动的客户端键
        // 这样可以避免内存无限增长，同时不影响热点客户端的性能
        if last_sweep.elapsed() >= Duration::from_secs(RATE_LIMITER_SWEEP_INTERVAL_SECS) {
            Self::prune_stale(requests, cutoff);
            *last_sweep = now;
        }

        if !requests.contains_key(key) && requests.len() >= self.max_keys {
            // 在淘汰之前，先尝试清理过期的条目（机会性清理）
            // 这可能会释放出一些空间，避免不必要的淘汰
            Self::prune_stale(requests, cutoff);
            *last_sweep = now;

            if requests.len() >= self.max_keys {
                let evict_key = requests
                    .iter()
                    .min_by_key(|(_, timestamps)| timestamps.last().copied().unwrap_or(cutoff))
                    .map(|(k, _)| k.clone());
                if let Some(evict_key) = evict_key {
                    requests.remove(&evict_key);
                }
            }
        }

        let entry = requests.entry(key.to_owned()).or_default();
        entry.retain(|instant| *instant > cutoff);

        if entry.len() >= self.limit_per_window as usize {
            return false;
        }

        entry.push(now);
        true
    }
}

/// 配对请求和 Webhook 请求使用独立的滑动窗口限流策略。
#[derive(Debug)]
pub struct GatewayRateLimiter {
    /// 配对请求的限流器
    pair: SlidingWindowRateLimiter,
    /// Webhook 请求的限流器
    webhook: SlidingWindowRateLimiter,
}

impl GatewayRateLimiter {
    /// 设置配对和 Webhook 各自的每分钟限额，以及各自最多跟踪的客户端键数。
    pub fn new(pair_per_minute: u32, webhook_per_minute: u32, max_keys: usize) -> Self {
        let window = Duration::from_secs(RATE_LIMIT_WINDOW_SECS);
        Self {
            pair: SlidingWindowRateLimiter::new(pair_per_minute, window, max_keys),
            webhook: SlidingWindowRateLimiter::new(webhook_per_minute, window, max_keys),
        }
    }

    /// 按客户端键检查并记录配对请求，超限时返回 `false`。
    pub fn allow_pair(&self, key: &str) -> bool {
        self.pair.allow(key)
    }

    /// 按客户端或服务键检查并记录 Webhook 请求，超限时返回 `false`。
    pub fn allow_webhook(&self, key: &str) -> bool {
        self.webhook.allow(key)
    }
}

/// 线程安全的有界幂等性键存储。
/// TTL 内拒绝重复键；容量满时淘汰最早记录的键，重复访问不刷新时间。
#[derive(Debug)]
pub struct IdempotencyStore {
    /// 幂等性键的生存时间（TTL）
    ttl: Duration,
    /// 最大存储的幂等性键数量
    max_keys: usize,
    /// 幂等性键存储：键 -> 首次见到的时间
    pub(crate) keys: Mutex<HashMap<String, Instant>>,
}

impl IdempotencyStore {
    /// 设置键的 TTL 和容量；`max_keys` 至少为 1。
    pub fn new(ttl: Duration, max_keys: usize) -> Self {
        Self { ttl, max_keys: max_keys.max(1), keys: Mutex::new(HashMap::new()) }
    }

    /// 清理过期记录后，记录新键并返回 `true`；已有键返回 `false`。
    /// 容量满时淘汰最早记录的键。
    pub fn record_if_new(&self, key: &str) -> bool {
        let now = Instant::now();
        let mut keys = self.keys.lock();

        keys.retain(|_, seen_at| now.duration_since(*seen_at) < self.ttl);

        if keys.contains_key(key) {
            return false;
        }

        if keys.len() >= self.max_keys {
            let evict_key = keys.iter().min_by_key(|(_, seen_at)| *seen_at).map(|(k, _)| k.clone());
            if let Some(evict_key) = evict_key {
                keys.remove(&evict_key);
            }
        }

        keys.insert(key.to_owned(), now);
        true
    }
}

#[cfg(test)]
#[path = "limits_tests.rs"]
mod limits_tests;

#[cfg(test)]
#[path = "limits_idempotency_tests.rs"]
mod idempotency_tests;
#[cfg(test)]
#[path = "limits_rate_limiter_tests.rs"]
mod rate_limiter_tests;
