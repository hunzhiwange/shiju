//! 验证重载时连接凭据、签名密钥和禁用状态一致更新。
use super::*;

#[test]
fn channel_reload_replaces_webhook_auth_and_disables_removed_channels() {
    let mut config = ChannelsConfig {
        webhook: Some(
            serde_json::from_value(serde_json::json!({"port":8787,"secret":"first-secret"})).unwrap(),
        ),
        ..ChannelsConfig::default()
    };
    let first = build_gateway_channels(&config);
    assert_eq!(
        first.webhook_secret_hash.as_deref(),
        Some(hash_webhook_secret("first-secret").as_str())
    );
    config.webhook.as_mut().unwrap().secret = Some("second-secret".into());
    let second = build_gateway_channels(&config);
    assert_eq!(
        second.webhook_secret_hash.as_deref(),
        Some(hash_webhook_secret("second-secret").as_str())
    );
    let disabled = build_gateway_channels(&ChannelsConfig::default());
    assert!(disabled.webhook_secret_hash.is_none());
    assert!(disabled.qq.is_none());
    assert!(!disabled.qq_webhook_enabled);
}

#[test]
fn channel_reload_excludes_unavailable_credentials_without_erasing_config() {
    let mut config: ChannelsConfig = serde_json::from_value(serde_json::json!({
        "cli": true,
        "webhook": {"port":8787, "secret":"enc2:not-hex"},
        "qq": {"app_id":"fixture", "app_secret":"enc2:not-hex", "receive_mode":"webhook"}
    }))
    .unwrap();
    config.unavailable_channels.insert("webhook:default".into());
    config.unavailable_channels.insert("qq:default".into());
    let runtime = build_gateway_channels(&config);
    assert!(runtime.webhook_disabled);
    assert!(runtime.qq.is_none());
    assert!(config.webhook.is_some());
    assert!(config.qq.is_some());
}
