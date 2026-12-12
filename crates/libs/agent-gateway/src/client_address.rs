use axum::http::HeaderMap;
use std::net::{IpAddr, SocketAddr};

pub fn parse_client_ip(value: &str) -> Option<IpAddr> {
    let value = value.trim().trim_matches('"').trim();
    if value.is_empty() {
        return None;
    }

    if let Ok(ip) = value.parse::<IpAddr>() {
        return Some(ip);
    }

    if let Ok(addr) = value.parse::<SocketAddr>() {
        return Some(addr.ip());
    }

    let value = value.trim_matches(['[', ']']);
    value.parse::<IpAddr>().ok()
}

pub fn forwarded_client_ip(headers: &HeaderMap) -> Option<IpAddr> {
    if let Some(xff) = headers.get("X-Forwarded-For").and_then(|v| v.to_str().ok()) {
        for candidate in xff.split(',') {
            if let Some(ip) = parse_client_ip(candidate) {
                return Some(ip);
            }
        }
    }

    headers.get("X-Real-IP").and_then(|v| v.to_str().ok()).and_then(parse_client_ip)
}

pub fn client_key_from_request(
    peer_addr: Option<SocketAddr>,
    headers: &HeaderMap,
    trust_forwarded_headers: bool,
) -> String {
    if trust_forwarded_headers
        && let Some(ip) = forwarded_client_ip(headers) {
            return ip.to_string();
        }

    peer_addr.map(|addr| addr.ip().to_string()).unwrap_or_else(|| "unknown".to_string())
}

#[cfg(test)]
#[path = "client_key_tests.rs"]
mod client_key_tests;
