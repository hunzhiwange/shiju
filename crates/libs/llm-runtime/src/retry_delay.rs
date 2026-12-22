use message_types as message;

pub const RETRY_INITIAL_DELAY: u64 = 2000;

pub const RETRY_BACKOFF_FACTOR: u64 = 2;

pub const RETRY_MAX_DELAY_NO_HEADERS: u64 = 30_000;

pub const RETRY_MAX_DELAY: u64 = 2_147_483_647;

#[doc(hidden)]
pub fn pow_u64(base: u64, exp: u64) -> u64 {
    let mut out = 1u64;
    for _ in 0..exp {
        out = out.saturating_mul(base);
    }
    out
}

#[doc(hidden)]
pub fn header_value_case_insensitive<'a>(
    headers: &'a std::collections::HashMap<String, String>,
    key: &str,
) -> Option<&'a str> {
    let key_lower = key.to_ascii_lowercase();
    headers.iter().find(|(k, _)| k.to_ascii_lowercase() == key_lower).map(|(_, v)| v.as_str())
}

pub fn retry_after_ms(error: &message::AssistantError) -> Option<u64> {
    let message::AssistantError::APIError { response_headers: Some(headers), .. } = error else {
        return None;
    };

    if let Some(value) = header_value_case_insensitive(headers, "retry-after-ms")
        && let Ok(ms) = value.trim().parse::<f64>()
        && ms.is_finite() && ms >= 0.0
    {
        return Some(ms.ceil() as u64);
    }

    if let Some(value) = header_value_case_insensitive(headers, "retry-after")
        && let Ok(seconds) = value.trim().parse::<f64>()
        && seconds.is_finite() && seconds >= 0.0
    {
        return Some((seconds * 1000.0).ceil() as u64);
    }

    None
}

pub fn delay(attempt: u64, error: Option<&message::AssistantError>) -> u64 {
    if let Some(wait_ms) = error.and_then(retry_after_ms) {
        return wait_ms;
    }
    let attempt = attempt.max(1);
    let computed = RETRY_INITIAL_DELAY.saturating_mul(pow_u64(RETRY_BACKOFF_FACTOR, attempt - 1));
    if matches!(error, Some(message::AssistantError::APIError { response_headers: Some(_), .. })) {
        return computed;
    }
    computed.min(RETRY_MAX_DELAY_NO_HEADERS)
}
