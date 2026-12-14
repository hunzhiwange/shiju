use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;
use config_gateway::GatewaySkey;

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
    hash: String,
    expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct PairingGuard {
    require_pairing: Arc<AtomicBool>,

    pairing_code: Arc<Mutex<Option<String>>>,

    skeys: Arc<Mutex<Vec<SkeyEntry>>>,

    failed_attempts: Arc<Mutex<(HashMap<String, FailedAttemptState>, Instant)>>,
}

impl PairingGuard {
    pub fn new(require_pairing: bool, existing_tokens: &[String]) -> Self {
        let tokens: HashSet<String> = existing_tokens
            .iter()
            .map(|t| if is_token_hash(t) { t.clone() } else { hash_token(t) })
            .collect();
        let skeys = tokens
            .iter()
            .map(|hash| SkeyEntry { enabled: true, hash: hash.clone(), expires_at: None })
            .collect::<Vec<_>>();

        let code = if require_pairing && tokens.is_empty() { Some(generate_code()) } else { None };

        Self {
            require_pairing: Arc::new(AtomicBool::new(require_pairing)),
            pairing_code: Arc::new(Mutex::new(code)),
            skeys: Arc::new(Mutex::new(skeys)),
            failed_attempts: Arc::new(Mutex::new((HashMap::new(), Instant::now()))),
        }
    }

    pub fn from_skeys(auth_enabled: bool, configured_skeys: &[GatewaySkey]) -> Self {
        let skeys = configured_skeys.iter().filter_map(skey_entry_from_config).collect::<Vec<_>>();

        Self {
            require_pairing: Arc::new(AtomicBool::new(auth_enabled)),
            pairing_code: Arc::new(Mutex::new(None)),
            skeys: Arc::new(Mutex::new(skeys)),
            failed_attempts: Arc::new(Mutex::new((HashMap::new(), Instant::now()))),
        }
    }

    pub fn update_from_skeys(&self, auth_enabled: bool, configured_skeys: &[GatewaySkey]) {
        let skeys = configured_skeys.iter().filter_map(skey_entry_from_config).collect::<Vec<_>>();
        *self.skeys.lock() = skeys;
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
                    let mut skeys = self.skeys.lock();
                    let hash = hash_token(&token);
                    if !skeys.iter().any(|entry| entry.hash == hash) {
                        skeys.push(SkeyEntry { enabled: true, hash, expires_at: None });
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
        let hashed = hash_token(trimmed);
        let now = Utc::now();
        let skeys = self.skeys.lock();
        skeys.iter().any(|entry| {
            entry.enabled
                && !entry.expires_at.as_ref().is_some_and(|expires_at| now >= *expires_at)
                && constant_time_eq(&entry.hash, &hashed)
        })
    }

    pub fn is_paired(&self) -> bool {
        self.active_skey_count() > 0
    }

    pub fn active_skey_count(&self) -> usize {
        let now = Utc::now();
        let skeys = self.skeys.lock();
        skeys
            .iter()
            .filter(|entry| {
                entry.enabled
                    && !entry.expires_at.as_ref().is_some_and(|expires_at| now >= *expires_at)
            })
            .count()
    }

    pub fn tokens(&self) -> Vec<String> {
        let skeys = self.skeys.lock();
        skeys.iter().map(|entry| entry.hash.clone()).collect()
    }
}

fn skey_entry_from_config(config: &GatewaySkey) -> Option<SkeyEntry> {
    let raw_skey = config.skey.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let hash = match raw_skey {
        Some(skey) => hash_token(skey),
        None => config.skey_hash.trim().to_ascii_lowercase(),
    };
    if !is_token_hash(&hash) {
        return None;
    }

    let expires_at = match config.expires_at.as_deref().map(str::trim) {
        Some(value) if !value.is_empty() => match DateTime::parse_from_rfc3339(value) {
            Ok(parsed) => Some(parsed.with_timezone(&Utc)),
            Err(_) => return None,
        },
        _ => None,
    };

    Some(SkeyEntry { enabled: config.enabled, hash, expires_at })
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
