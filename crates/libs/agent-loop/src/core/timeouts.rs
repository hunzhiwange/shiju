use super::constants::{CHANNEL_MESSAGE_TIMEOUT_SCALE_CAP, MIN_CHANNEL_MESSAGE_TIMEOUT_SECS};

#[cfg(test)]
#[path = "timeouts_tests.rs"]
mod timeouts_tests;

pub fn effective_message_timeout_secs(configured: u64) -> u64 {
    configured.max(MIN_CHANNEL_MESSAGE_TIMEOUT_SECS)
}

pub fn message_timeout_budget_secs(message_timeout_secs: u64, max_iterations: usize) -> u64 {
    let iterations = max_iterations.max(1) as u64;

    let scale = iterations.min(CHANNEL_MESSAGE_TIMEOUT_SCALE_CAP);

    message_timeout_secs.saturating_mul(scale)
}
