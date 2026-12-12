use super::*;
use std::time::{Duration, Instant};

#[test]
fn lark_group_response_requires_matching_bot_mention_when_ids_available() {
    let mentions = vec![serde_json::json!({
        "id": { "open_id": "ou_other" }
    })];
    assert!(!should_respond_in_group(true, "ou_user", &[], Some("ou_bot"), &mentions, &[]));

    let mentions = vec![serde_json::json!({
        "id": { "open_id": "ou_bot" }
    })];
    assert!(should_respond_in_group(true, "ou_user", &[], Some("ou_bot"), &mentions, &[]));
}

#[test]
fn lark_group_response_requires_resolved_open_id_when_mention_only_enabled() {
    let mentions = vec![serde_json::json!({
        "id": { "open_id": "ou_any" }
    })];
    assert!(!should_respond_in_group(true, "ou_user", &[], None, &mentions, &[]));
}

#[test]
fn lark_group_response_allows_post_mentions_for_bot_open_id() {
    assert!(should_respond_in_group(
        true,
        "ou_user",
        &[],
        Some("ou_bot"),
        &[],
        &[String::from("ou_bot")]
    ));
}

#[test]
fn lark_group_response_allows_sender_override_without_mention() {
    assert!(should_respond_in_group(
        true,
        "ou_priority_user",
        &[String::from("ou_priority_user")],
        Some("ou_bot"),
        &[],
        &[]
    ));
}

#[test]
fn lark_should_refresh_token_on_http_401() {
    let body = serde_json::json!({ "code": 0 });
    assert!(should_refresh_lark_tenant_token(reqwest::StatusCode::UNAUTHORIZED, &body));
}

#[test]
fn lark_should_refresh_token_on_body_code_99991663() {
    let body = serde_json::json!({
        "code": LARK_INVALID_ACCESS_TOKEN_CODE,
        "msg": "Invalid access token for authorization."
    });
    assert!(should_refresh_lark_tenant_token(reqwest::StatusCode::OK, &body));
}

#[test]
fn lark_should_not_refresh_token_on_success_body() {
    let body = serde_json::json!({ "code": 0, "msg": "ok" });
    assert!(!should_refresh_lark_tenant_token(reqwest::StatusCode::OK, &body));
}

#[test]
fn lark_extract_token_ttl_seconds_supports_expire_and_expires_in() {
    let body_expire = serde_json::json!({ "expire": 7200 });
    let body_expires_in = serde_json::json!({ "expires_in": 3600 });
    let body_missing = serde_json::json!({});

    assert_eq!(extract_lark_token_ttl_seconds(&body_expire), 7200);
    assert_eq!(extract_lark_token_ttl_seconds(&body_expires_in), 3600);
    assert_eq!(extract_lark_token_ttl_seconds(&body_missing), LARK_DEFAULT_TOKEN_TTL.as_secs());
}

#[test]
fn lark_next_token_refresh_deadline_reserves_refresh_skew() {
    let now = Instant::now();
    let regular = next_token_refresh_deadline(now, 7200);
    let short_ttl = next_token_refresh_deadline(now, 60);

    assert_eq!(regular.duration_since(now), Duration::from_secs(7080));
    assert_eq!(short_ttl.duration_since(now), Duration::from_secs(1));
}

#[test]
fn lark_ensure_send_success_rejects_non_zero_code() {
    let ok = serde_json::json!({ "code": 0 });
    let bad = serde_json::json!({ "code": 12345, "msg": "bad request" });

    assert!(ensure_lark_send_success(reqwest::StatusCode::OK, &ok, "test").is_ok());
    assert!(ensure_lark_send_success(reqwest::StatusCode::OK, &bad, "test").is_err());
}
