#[test]
fn gateway_defaults_cover_auth_and_rate_limits() {
    let config = super::GatewayConfig::default();
    assert_eq!(super::DEFAULT_GATEWAY_PORT, if cfg!(debug_assertions) { 42_617 } else { 14_682 });
    assert_eq!(config.port, super::DEFAULT_GATEWAY_PORT);
    assert_eq!(config.host, "127.0.0.1");
    assert!(!config.auth_enabled);
    assert!(config.skeys.is_empty());
    assert_eq!(config.webhook_rate_limit_per_minute, 60);
    assert_eq!(config.idempotency_ttl_secs, 300);
}

#[test]
fn tunnel_defaults_to_disabled() {
    let tunnel = super::TunnelConfig::default();
    assert_eq!(tunnel.provider, "none");
}

#[test]
fn gateway_skey_defaults_to_enabled_for_legacy_configs() {
    let skey: super::GatewaySkey = serde_json::from_value(serde_json::json!({
        "skey_hash": "a".repeat(64),
        "name": "legacy"
    }))
    .unwrap();

    assert!(skey.enabled);
    assert!(skey.masked_skey.is_empty());
}
