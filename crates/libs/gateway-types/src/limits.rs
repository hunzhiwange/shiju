use parking_lot::Mutex;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const RATE_LIMIT_WINDOW_SECS: u64 = 60;

pub const RATE_LIMIT_MAX_KEYS_DEFAULT: usize = 10_000;

pub const IDEMPOTENCY_MAX_KEYS_DEFAULT: usize = 10_000;

pub const RATE_LIMITER_SWEEP_INTERVAL_SECS: u64 = 300;

#[derive(Debug)]
pub struct SlidingWindowRateLimiter {
    limit_per_window: u32,
    window: Duration,
    max_keys: usize,
    pub(crate) requests: Mutex<(HashMap<String, Vec<Instant>>, Instant)>,
}

impl SlidingWindowRateLimiter {
    pub fn new(limit_per_window: u32, window: Duration, max_keys: usize) -> Self {
        Self {
            limit_per_window,
            window,
            max_keys: max_keys.max(1),
            requests: Mutex::new((HashMap::new(), Instant::now())),
        }
    }

    fn prune_stale(requests: &mut HashMap<String, Vec<Instant>>, cutoff: Instant) {
        requests.retain(|_, timestamps| {
            timestamps.retain(|t| *t > cutoff);
            !timestamps.is_empty()
        });
    }

    pub fn allow(&self, key: &str) -> bool {
        if self.limit_per_window == 0 {
            return true;
        }

        let now = Instant::now();
        let cutoff = now.checked_sub(self.window).unwrap_or_else(Instant::now);

        let mut guard = self.requests.lock();
        let (requests, last_sweep) = &mut *guard;

        if last_sweep.elapsed() >= Duration::from_secs(RATE_LIMITER_SWEEP_INTERVAL_SECS) {
            Self::prune_stale(requests, cutoff);
            *last_sweep = now;
        }

        if !requests.contains_key(key) && requests.len() >= self.max_keys {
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

#[derive(Debug)]
pub struct GatewayRateLimiter {
    pair: SlidingWindowRateLimiter,
    webhook: SlidingWindowRateLimiter,
}

impl GatewayRateLimiter {
    pub fn new(pair_per_minute: u32, webhook_per_minute: u32, max_keys: usize) -> Self {
        let window = Duration::from_secs(RATE_LIMIT_WINDOW_SECS);
        Self {
            pair: SlidingWindowRateLimiter::new(pair_per_minute, window, max_keys),
            webhook: SlidingWindowRateLimiter::new(webhook_per_minute, window, max_keys),
        }
    }

    pub fn allow_pair(&self, key: &str) -> bool {
        self.pair.allow(key)
    }

    pub fn allow_webhook(&self, key: &str) -> bool {
        self.webhook.allow(key)
    }
}

pub const IDEMPOTENCY_SWEEP_INTERVAL_SECS: u64 = 60;

#[derive(Debug)]
pub struct IdempotencyStore {
    ttl: Duration,
    max_keys: usize,
    sweep_interval: Duration,
    last_sweep: Mutex<Instant>,
    pub(crate) keys: Mutex<HashMap<String, Instant>>,
}

impl IdempotencyStore {
    pub fn new(ttl: Duration, max_keys: usize) -> Self {
        let sweep_interval =
            ttl.clamp(Duration::from_secs(1), Duration::from_secs(IDEMPOTENCY_SWEEP_INTERVAL_SECS));
        Self {
            ttl,
            max_keys: max_keys.max(1),
            sweep_interval,
            last_sweep: Mutex::new(Instant::now()),
            keys: Mutex::new(HashMap::new()),
        }
    }

    pub fn record_if_new(&self, key: &str) -> bool {
        let now = Instant::now();
        let mut keys = self.keys.lock();

        if let Some(seen_at) = keys.get_mut(key) {
            if now.duration_since(*seen_at) < self.ttl {
                return false;
            }
            *seen_at = now;
            return true;
        }

        let due_for_sweep = {
            let last_sweep = self.last_sweep.lock();
            now.saturating_duration_since(*last_sweep) >= self.sweep_interval
        };
        if due_for_sweep || keys.len() >= self.max_keys {
            keys.retain(|_, seen_at| now.duration_since(*seen_at) < self.ttl);
            *self.last_sweep.lock() = now;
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
