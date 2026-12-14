#![allow(unexpected_cfgs)]

use once_cell::sync::Lazy;
use std::sync::Mutex;
#[cfg(any(test, coverage))]
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prefix {
    Session,
    Message,
    Permission,
    Question,
    User,
    Part,
    Pty,
    Tool,
}

impl Prefix {
    pub fn as_str(self) -> &'static str {
        match self {
            Prefix::Session => "ses",
            Prefix::Message => "msg",
            Prefix::Permission => "per",
            Prefix::Question => "que",
            Prefix::User => "usr",
            Prefix::Part => "prt",
            Prefix::Pty => "pty",
            Prefix::Tool => "tool",
        }
    }
}

#[derive(Debug)]
pub enum Error {
    PrefixMismatch {
        id: String,
        expected_prefix: &'static str,
    },
    Random(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::PrefixMismatch { id, expected_prefix } => {
                write!(f, "ID {} does not start with {}", id, expected_prefix)
            }
            Error::Random(msg) => write!(f, "{}", msg),
        }
    }
}

impl std::error::Error for Error {}

const LENGTH: usize = 26;

#[derive(Debug, Default, Clone, Copy)]
struct State {
    last_timestamp_ms: u64,
    counter: u64,
}

static STATE: Lazy<Mutex<State>> = Lazy::new(|| Mutex::new(State::default()));

#[cfg(any(test, coverage))]
static FORCE_RANDOM_ERROR: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u64 {
    runtime_time::now_ms()
}

fn random_base62(length: usize) -> Result<String, Error> {
    const CHARS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let mut bytes = vec![0u8; length];
    #[cfg(any(test, coverage))]
    if FORCE_RANDOM_ERROR.swap(false, Ordering::SeqCst) {
        return Err(Error::Random("forced random error".to_string()));
    }
    fill_random(&mut bytes)?;

    let mut out = String::with_capacity(length);
    for b in bytes {
        out.push(CHARS[(b as usize) % 62] as char);
    }
    Ok(out)
}

#[cfg(not(any(test, coverage)))]
fn fill_random(bytes: &mut [u8]) -> Result<(), Error> {
    getrandom::fill(bytes).map_err(|e| Error::Random(e.to_string()))
}

#[cfg(any(test, coverage))]
fn fill_random(bytes: &mut [u8]) -> Result<(), Error> {
    getrandom::fill(bytes).expect("test randomness should be available");
    Ok(())
}

pub fn schema(prefix: Prefix, value: &str) -> bool {
    value.starts_with(prefix.as_str())
}

pub fn ascending(prefix: Prefix, given: Option<&str>) -> Result<String, Error> {
    generate_id(prefix, false, given)
}

pub fn descending(prefix: Prefix, given: Option<&str>) -> Result<String, Error> {
    generate_id(prefix, true, given)
}

fn generate_id(prefix: Prefix, descending: bool, given: Option<&str>) -> Result<String, Error> {
    let Some(given) = given else {
        return create(prefix, descending, None);
    };
    let expected = prefix.as_str();
    if !given.starts_with(expected) {
        return Err(Error::PrefixMismatch { id: given.to_string(), expected_prefix: expected });
    }
    Ok(given.to_string())
}

pub fn create(
    prefix: Prefix,
    descending: bool,
    timestamp_ms: Option<u64>,
) -> Result<String, Error> {
    let current_timestamp = timestamp_ms.unwrap_or_else(now_ms);

    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());

    if current_timestamp != state.last_timestamp_ms {
        state.last_timestamp_ms = current_timestamp;
        state.counter = 0;
    }
    state.counter = state.counter.saturating_add(1);

    let mut now = current_timestamp.saturating_mul(0x1000).saturating_add(state.counter);

    if descending {
        now = !now;
    }

    let mut time_hex = String::with_capacity(12);
    for i in 0..6 {
        let shift = 40 - 8 * i;
        let byte = ((now >> shift) & 0xff) as u8;
        time_hex.push_str(&format!("{:02x}", byte));
    }

    let rand = random_base62(LENGTH - 12)?;
    Ok(format!("{}_{}{}", prefix.as_str(), time_hex, rand))
}

pub fn timestamp(id: &str) -> Option<u64> {
    let (prefix, _) = id.split_once('_')?;

    let start = prefix.len() + 1;
    let end = start + 12;

    let hex = id.get(start..end)?;
    let encoded = u64::from_str_radix(hex, 16).ok()?;

    Some(encoded / 0x1000)
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
