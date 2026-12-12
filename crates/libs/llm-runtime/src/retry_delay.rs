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

pub fn delay(attempt: u64, error: Option<&message::AssistantError>) -> u64 {
    let attempt = attempt.max(1);

    if let Some(message::AssistantError::APIError { response_headers, .. }) = error
        && let Some(headers) = response_headers {
            if let Some(v) = header_value_case_insensitive(headers, "retry-after-ms")
                && let Ok(parsed) = v.trim().parse::<f64>()
                    && parsed.is_finite() && parsed >= 0.0 {
                        return parsed.ceil() as u64;
                    }

            if let Some(v) = header_value_case_insensitive(headers, "retry-after")
                && let Ok(parsed) = v.trim().parse::<f64>()
                    && parsed.is_finite() && parsed >= 0.0 {
                        return (parsed * 1000.0).ceil() as u64;
                    }

            return RETRY_INITIAL_DELAY.saturating_mul(pow_u64(RETRY_BACKOFF_FACTOR, attempt - 1));
        }

    let computed = RETRY_INITIAL_DELAY.saturating_mul(pow_u64(RETRY_BACKOFF_FACTOR, attempt - 1));
    computed.min(RETRY_MAX_DELAY_NO_HEADERS)
}
