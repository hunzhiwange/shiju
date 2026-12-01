//! Runtime model and provider contracts.

mod types;

pub use types::*;

mod provider;

pub use provider::*;

mod connections;
pub use connections::*;

/// Xiaomi uses these prefixes for personal and team Token Plan credentials.
pub fn has_xiaomi_token_plan_prefix(key: &str) -> bool {
    let key = key.trim();
    key.starts_with("tp-") || key.starts_with("ttp-")
}
