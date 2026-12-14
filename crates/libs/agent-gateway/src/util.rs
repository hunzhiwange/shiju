pub fn hash_webhook_secret(value: &str) -> String {
    use sha2::{Digest, Sha256};

    let digest = Sha256::digest(value.as_bytes());
    hex::encode(digest)
}

pub use crate::client_address::{parse_client_ip, forwarded_client_ip, client_key_from_request};

pub fn normalize_max_keys(configured: usize, fallback: usize) -> usize {
    if configured == 0 { fallback.max(1) } else { configured }
}

#[cfg(test)]
#[path = "util_tests.rs"]
mod util_tests;
