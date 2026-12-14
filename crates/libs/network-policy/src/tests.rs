use super::{
    DomainPolicy, UrlSchemePolicy, extract_host, host_matches_allowlist, is_private_or_local_host,
    normalize_allowed_domains, normalize_domain, validate_url,
};

#[test]
fn normalize_domain_strips_scheme_and_path() {
    let got = normalize_domain("https://Docs.Example.com/path").unwrap();
    assert_eq!(got, "docs.example.com");
}

#[test]
fn normalize_domain_rejects_whitespace() {
    assert!(normalize_domain("exa mple.com").is_none());
}

#[test]
fn normalize_allowed_domains_deduplicates() {
    let got = normalize_allowed_domains(vec![
        "example.com".into(),
        "EXAMPLE.COM".into(),
        "https://example.com/".into(),
    ]);
    assert_eq!(got, vec!["example.com".to_string()]);
}

#[test]
fn host_matches_allowlist_exact() {
    assert!(host_matches_allowlist("example.com", &["example.com".into()]));
}

#[test]
fn host_matches_allowlist_subdomain() {
    assert!(host_matches_allowlist("docs.example.com", &["example.com".into()]));
}

#[test]
fn host_matches_allowlist_wildcard_pattern() {
    assert!(host_matches_allowlist("api.example.com", &["*.example.com".into()]));
    assert!(host_matches_allowlist("example.com", &["*.example.com".into()]));
}

#[test]
fn host_matches_allowlist_global_wildcard() {
    assert!(host_matches_allowlist("example.net", &["*".into()]));
}

#[test]
fn extract_host_supports_http_and_https() {
    let host =
        extract_host("http://api.example.com/path", UrlSchemePolicy::HttpOrHttps, "http_request")
            .unwrap();
    assert_eq!(host, "api.example.com");
}

#[test]
fn extract_host_rejects_non_https_when_https_only() {
    let err = extract_host("http://example.com", UrlSchemePolicy::HttpsOnly, "browser_open")
        .unwrap_err()
        .to_string();
    assert!(err.contains("Only https://"));
}

#[test]
fn extract_host_rejects_userinfo() {
    let err = extract_host("https://user@example.com", UrlSchemePolicy::HttpsOnly, "browser_open")
        .unwrap_err()
        .to_string();
    assert!(err.contains("userinfo"));
}

#[test]
fn extract_host_rejects_ipv6_literal() {
    let err = extract_host("https://[::1]:8443", UrlSchemePolicy::HttpsOnly, "browser_open")
        .unwrap_err()
        .to_string();
    assert!(err.contains("IPv6"));
}

#[test]
fn private_host_detection_localhost() {
    assert!(is_private_or_local_host("localhost"));
    assert!(is_private_or_local_host("api.localhost"));
}

#[test]
fn private_host_detection_private_ipv4() {
    assert!(is_private_or_local_host("10.0.0.1"));
    assert!(is_private_or_local_host("172.16.0.1"));
    assert!(is_private_or_local_host("192.168.1.5"));
}

#[test]
fn private_host_detection_public_ipv4() {
    assert!(!is_private_or_local_host("8.8.8.8"));
}

#[test]
fn private_host_detection_ipv6_local() {
    assert!(is_private_or_local_host("::1"));
    assert!(is_private_or_local_host("fd00::1"));
}

#[test]
fn private_host_detection_ipv6_public() {
    assert!(!is_private_or_local_host("2607:f8b0:4004:800::200e"));
}

fn policy<'a>(allowed_domains: &'a [String], blocked_domains: &'a [String]) -> DomainPolicy<'a> {
    DomainPolicy {
        allowed_domains,
        blocked_domains,
        allowed_field_name: "web_fetch.allowed_domains",
        blocked_field_name: Some("web_fetch.blocked_domains"),
        empty_allowed_message: "allowed domains must be configured",
        scheme_policy: UrlSchemePolicy::HttpOrHttps,
        ipv6_error_context: "web_fetch",
    }
}

#[test]
fn validate_url_accepts_public_allowed_host() {
    let allowed = vec!["example.com".to_string()];
    let blocked: Vec<String> = Vec::new();
    let got = validate_url("https://docs.example.com/path", &policy(&allowed, &blocked)).unwrap();
    assert_eq!(got, "https://docs.example.com/path");
}

#[test]
fn validate_url_rejects_blocked_host() {
    let allowed = vec!["*".to_string()];
    let blocked = vec!["example.com".to_string()];
    let err =
        validate_url("https://example.com", &policy(&allowed, &blocked)).unwrap_err().to_string();
    assert!(err.contains("blocked_domains"));
}

#[test]
fn validate_url_rejects_private_host() {
    let allowed = vec!["*".to_string()];
    let blocked: Vec<String> = Vec::new();
    let err =
        validate_url("https://127.0.0.1", &policy(&allowed, &blocked)).unwrap_err().to_string();
    assert!(err.contains("local/private"));
}

#[test]
fn validate_url_rejects_allowlist_miss() {
    let allowed = vec!["example.com".to_string()];
    let blocked: Vec<String> = Vec::new();
    let err =
        validate_url("https://google.com", &policy(&allowed, &blocked)).unwrap_err().to_string();
    assert!(err.contains("allowed_domains"));
}

#[test]
fn validate_url_rejects_empty_allowlist() {
    let allowed: Vec<String> = Vec::new();
    let blocked: Vec<String> = Vec::new();
    let err =
        validate_url("https://example.com", &policy(&allowed, &blocked)).unwrap_err().to_string();
    assert!(err.contains("allowed domains must be configured"));
}
