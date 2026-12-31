use arc_swap::ArcSwap;
use chrono::{DateTime, Utc};
use config_gateway::GatewaySkey;
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;

const MAX_PAIR_ATTEMPTS: u32 = 5;

const PAIR_LOCKOUT_SECS: u64 = 300;

const MAX_TRACKED_CLIENTS: usize = 10_000;

const FAILED_ATTEMPT_RETENTION_SECS: u64 = 900;

const FAILED_ATTEMPT_SWEEP_INTERVAL_SECS: u64 = 300;

#[derive(Debug, Clone, Copy)]
struct FailedAttemptState {
    count: u32,
    lockout_until: Option<Instant>,
    last_attempt: Instant,
}

#[derive(Debug, Clone)]
struct SkeyEntry {
    enabled: bool,
    hash_bytes: [u8; 32],
    expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct PairingGuard {
    require_pairing: Arc<AtomicBool>,

    pairing_code: Arc<Mutex<Option<String>>>,

    skeys: Arc<ArcSwap<Vec<SkeyEntry>>>,

    skeys_write_lock: Arc<Mutex<()>>,

    failed_attempts: Arc<Mutex<(HashMap<String, FailedAttemptState>, Instant)>>,
}

impl PairingGuard {
    pub fn new(require_pairing: bool, existing_tokens: &[String]) -> Self {
        let mut seen = HashSet::new();
        let mut skeys = Vec::new();
        for token in existing_tokens {
            let hash_bytes = decode_hash_hex(token).unwrap_or_else(|| hash_token_bytes(token));
            if seen.insert(hash_bytes) {
                skeys.push(SkeyEntry { enabled: true, hash_bytes, expires_at: None });
            }
        }

        let code = if require_pairing && skeys.is_empty() { Some(generate_code()) } else { None };

        Self {
            require_pairing: Arc::new(AtomicBool::new(require_pairing)),
            pairing_code: Arc::new(Mutex::new(code)),
            skeys: Arc::new(ArcSwap::from_pointee(skeys)),
            skeys_write_lock: Arc::new(Mutex::new(())),
            failed_attempts: Arc::new(Mutex::new((HashMap::new(), Instant::now()))),
        }
    }

    pub fn from_skeys(auth_enabled: bool, configured_skeys: &[GatewaySkey]) -> Self {
        let skeys = configured_skeys.iter().filter_map(skey_entry_from_config).collect::<Vec<_>>();

        Self {
            require_pairing: Arc::new(AtomicBool::new(auth_enabled)),
            pairing_code: Arc::new(Mutex::new(None)),
            skeys: Arc::new(ArcSwap::from_pointee(skeys)),
            skeys_write_lock: Arc::new(Mutex::new(())),
            failed_attempts: Arc::new(Mutex::new((HashMap::new(), Instant::now()))),
        }
    }

    pub fn update_from_skeys(&self, auth_enabled: bool, configured_skeys: &[GatewaySkey]) {
        let skeys = configured_skeys.iter().filter_map(skey_entry_from_config).collect::<Vec<_>>();
        let _write_guard = self.skeys_write_lock.lock();
        self.skeys.store(Arc::new(skeys));
        self.require_pairing.store(auth_enabled, Ordering::Relaxed);
    }

    pub fn pairing_code(&self) -> Option<String> {
        self.pairing_code.lock().clone()
    }

    pub fn ensure_pairing_code(&self) -> Option<String> {
        if !self.require_pairing() {
            return None;
        }

        let mut pairing_code = self.pairing_code.lock();
        if pairing_code.is_none() {
            *pairing_code = Some(generate_code());
        }
        pairing_code.clone()
    }

    pub fn require_pairing(&self) -> bool {
        self.require_pairing.load(Ordering::Relaxed)
    }

    pub fn auth_enabled(&self) -> bool {
        self.require_pairing()
    }

    fn try_pair_blocking(&self, code: &str, client_id: &str) -> Result<Option<String>, u64> {
        let client_id = normalize_client_key(client_id);
        let now = Instant::now();

        {
            let mut guard = self.failed_attempts.lock();
            let (ref mut map, ref mut last_sweep) = *guard;

            if now.duration_since(*last_sweep).as_secs() >= FAILED_ATTEMPT_SWEEP_INTERVAL_SECS {
                prune_failed_attempts(map, now);
                *last_sweep = now;
            }

            if let Some(until) = map.get(&client_id).and_then(|state| state.lockout_until) {
                if now < until {
                    let remaining = (until - now).as_secs();
                    return Err(remaining.max(1));
                }
                map.remove(&client_id);
            }
        }

        {
            let mut pairing_code = self.pairing_code.lock();
            if let Some(ref expected) = *pairing_code {
                if constant_time_eq(code.trim(), expected.trim()) {
                    {
                        let mut guard = self.failed_attempts.lock();
                        guard.0.remove(&client_id);
                    }

                    let token = generate_token();
                    let hash_bytes = hash_token_bytes(&token);
                    {
                        let _write_guard = self.skeys_write_lock.lock();
                        let current = self.skeys.load();
                        if !current.iter().any(|entry| entry.hash_bytes == hash_bytes) {
                            let mut next = (**current).clone();
                            next.push(SkeyEntry { enabled: true, hash_bytes, expires_at: None });
                            self.skeys.store(Arc::new(next));
                        }
                    }

                    *pairing_code = None;

                    return Ok(Some(token));
                }
            }
        }

        {
            let mut guard = self.failed_attempts.lock();
            let (ref mut map, _) = *guard;

            if map.len() >= MAX_TRACKED_CLIENTS {
                prune_failed_attempts(map, now);
            }
            if map.len() >= MAX_TRACKED_CLIENTS {
                if let Some(lru_key) =
                    map.iter().min_by_key(|(_, s)| s.last_attempt).map(|(k, _)| k.clone())
                {
                    map.remove(&lru_key);
                }
            }

            let entry = map.entry(client_id).or_insert(FailedAttemptState {
                count: 0,
                lockout_until: None,
                last_attempt: now,
            });

            entry.last_attempt = now;
            entry.count += 1;

            if entry.count >= MAX_PAIR_ATTEMPTS {
                entry.lockout_until = Some(now + std::time::Duration::from_secs(PAIR_LOCKOUT_SECS));
            }
        }

        Ok(None)
    }

    pub async fn try_pair(&self, code: &str, client_id: &str) -> Result<Option<String>, u64> {
        let this = self.clone();
        let code = code.to_string();
        let client_id = client_id.to_string();

        #[cfg(not(target_arch = "wasm32"))]
        {
            let handle =
                tokio::task::spawn_blocking(move || this.try_pair_blocking(&code, &client_id));

            match handle.await {
                Ok(result) => result,
                Err(err) => {
                    tracing::error!("配对工作线程失败: {err}");
                    Ok(None)
                }
            }
        }

        #[cfg(target_arch = "wasm32")]
        {
            this.try_pair_blocking(&code, &client_id)
        }
    }

    pub fn is_authenticated(&self, token: &str) -> bool {
        if !self.require_pairing() {
            return true;
        }
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return false;
        }
        let digest = hash_token_bytes(trimmed);
        let skeys = self.skeys.load();
        let mut now: Option<DateTime<Utc>> = None;
        skeys.iter().any(|entry| {
            if !entry.enabled {
                return false;
            }
            if let Some(expires_at) = entry.expires_at {
                let current = *now.get_or_insert_with(Utc::now);
                if current >= expires_at {
                    return false;
                }
            }
            constant_time_eq_bytes(&entry.hash_bytes, &digest)
        })
    }

    pub fn is_paired(&self) -> bool {
        self.active_skey_count() > 0
    }

    pub fn active_skey_count(&self) -> usize {
        let skeys = self.skeys.load();
        let mut now: Option<DateTime<Utc>> = None;
        skeys
            .iter()
            .filter(|entry| {
                if !entry.enabled {
                    return false;
                }
                if let Some(expires_at) = entry.expires_at {
                    let current = *now.get_or_insert_with(Utc::now);
                    if current >= expires_at {
                        return false;
                    }
                }
                true
            })
            .count()
    }

    pub fn tokens(&self) -> Vec<String> {
        let skeys = self.skeys.load();
        skeys.iter().map(|entry| hex::encode(entry.hash_bytes)).collect()
    }
}

fn skey_entry_from_config(config: &GatewaySkey) -> Option<SkeyEntry> {
    let raw_skey = config.skey.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let hash_bytes = match raw_skey {
        Some(skey) => hash_token_bytes(skey),
        None => decode_hash_hex(config.skey_hash.trim())?,
    };

    let expires_at = match config.expires_at.as_deref().map(str::trim) {
        Some(value) if !value.is_empty() => match DateTime::parse_from_rfc3339(value) {
            Ok(parsed) => Some(parsed.with_timezone(&Utc)),
            Err(_) => return None,
        },
        _ => None,
    };

    Some(SkeyEntry { enabled: config.enabled, hash_bytes, expires_at })
}

fn hash_token_bytes(token: &str) -> [u8; 32] {
    let digest = Sha256::digest(token.as_bytes());
    let mut out = [0_u8; 32];
    out.copy_from_slice(digest.as_ref());
    out
}

fn decode_hash_hex(value: &str) -> Option<[u8; 32]> {
    if !is_token_hash(value) {
        return None;
    }
    let mut out = [0_u8; 32];
    hex::decode_to_slice(value, &mut out).ok()?;
    Some(out)
}

fn constant_time_eq_bytes(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0_u8;
    for i in 0..32 {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

fn normalize_client_key(key: &str) -> String {
    let trimmed = key.trim();
    if trimmed.is_empty() { "unknown".to_string() } else { trimmed.to_string() }
}

fn prune_failed_attempts(map: &mut HashMap<String, FailedAttemptState>, now: Instant) {
    map.retain(|_, state| {
        now.duration_since(state.last_attempt).as_secs() < FAILED_ATTEMPT_RETENTION_SECS
    });
}

fn generate_code() -> String {
    const UPPER_BOUND: u32 = 1_000_000;
    const REJECT_THRESHOLD: u32 = (u32::MAX / UPPER_BOUND) * UPPER_BOUND;

    loop {
        let uuid = uuid::Uuid::new_v4();
        let bytes = uuid.as_bytes();
        let raw = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);

        if raw < REJECT_THRESHOLD {
            return format!("{:06}", raw % UPPER_BOUND);
        }
    }
}

fn generate_token() -> String {
    let bytes: [u8; 32] = rand::random();
    format!("zc_{}", hex::encode(bytes))
}

fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub fn hash_skey(skey: &str) -> String {
    hash_token(skey.trim())
}

pub fn masked_skey_name(skey: &str) -> String {
    let trimmed = skey.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let chars = trimmed.chars().collect::<Vec<_>>();
    if chars.len() <= 8 {
        return "*".repeat(chars.len().max(1));
    }

    let prefix = chars.iter().take(4).collect::<String>();
    let suffix =
        chars.iter().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<String>();
    format!("{prefix}***{suffix}")
}

fn is_token_hash(value: &str) -> bool {
    value.len() == 64 && value.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();

    let len_diff = a.len() ^ b.len();

    let max_len = a.len().max(b.len());
    let mut byte_diff = 0u8;
    for i in 0..max_len {
        let x = *a.get(i).unwrap_or(&0);
        let y = *b.get(i).unwrap_or(&0);
        byte_diff |= x ^ y;
    }

    (len_diff == 0) & (byte_diff == 0)
}

pub fn is_public_bind(host: &str) -> bool {
    !matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]" | "0:0:0:0:0:0:0:1")
}

#[cfg(test)]
#[path = "pairing_tests.rs"]
mod pairing_tests;

#[cfg(test)]
#[path = "pairing_legacy_security_tests.rs"]
mod legacy_security_tests;
