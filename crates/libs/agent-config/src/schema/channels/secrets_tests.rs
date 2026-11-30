// 覆盖渠道密钥的加解密往返、可选字段与错误上下文。

use super::{ChannelsConfig, decrypt_channel_secrets, encrypt_channel_secrets};
use secret_store::secrets::SecretStore;

// 启用与禁用加密的夹具并列存在，用于确认明文模式不会被意外改写。
#[test]
fn channel_secret_round_trip_is_noop_when_encryption_disabled() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SecretStore::new(tmp.path(), false);
    let mut channels = ChannelsConfig::default();

    encrypt_channel_secrets(&store, &mut channels).unwrap();
    decrypt_channel_secrets(&store, &mut channels).unwrap();

    assert!(channels.webhook.is_none());
}

#[test]
fn wecom_secret_round_trip_encrypts_at_rest() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SecretStore::new(tmp.path(), true);
    let mut channels: ChannelsConfig = serde_json::from_value(serde_json::json!({
        "cli": true,
        "wecom": {"bot_id": "bot-id", "secret": "plain-secret"}
    }))
    .unwrap();

    encrypt_channel_secrets(&store, &mut channels).unwrap();
    let encrypted = &channels.wecom.as_ref().unwrap().secret;
    assert!(SecretStore::is_encrypted(encrypted));
    assert!(!encrypted.contains("plain-secret"));

    decrypt_channel_secrets(&store, &mut channels).unwrap();
    assert_eq!(channels.wecom.unwrap().secret, "plain-secret");
}

#[test]
fn wechat_token_round_trip_encrypts_at_rest() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SecretStore::new(tmp.path(), true);
    let mut channels: ChannelsConfig = serde_json::from_value(serde_json::json!({
        "cli": true,
        "wechat": {"bot_token": "plain-token"}
    }))
    .unwrap();

    encrypt_channel_secrets(&store, &mut channels).unwrap();
    let encrypted = &channels.wechat.as_ref().unwrap().bot_token;
    assert!(SecretStore::is_encrypted(encrypted));
    assert!(!encrypted.contains("plain-token"));

    decrypt_channel_secrets(&store, &mut channels).unwrap();
    assert_eq!(channels.wechat.unwrap().bot_token, "plain-token");
}

#[test]
fn channel_secret_decrypt_error_identifies_named_instance_optional_field() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SecretStore::new(tmp.path(), true);
    let mut channels: ChannelsConfig = serde_json::from_value(serde_json::json!({
        "cli": true,
        "feishu_instances": [{
            "id": "cn",
            "app_id": "feishu-app",
            "app_secret": "plain-secret",
            "encrypt_key": "enc2:not-hex"
        }]
    }))
    .unwrap();

    let err = decrypt_channel_secrets(&store, &mut channels).unwrap_err().to_string();

    assert!(
        err.contains("Failed to decrypt config.channels_config.feishu_instances.cn.encrypt_key")
    );
    assert_eq!(channels.feishu_instances[0].config.encrypt_key.as_deref(), Some("enc2:not-hex"));
}

#[test]
fn channel_secret_encrypt_error_identifies_named_instance_field() {
    let tmp = tempfile::tempdir().unwrap();
    let blocked_path = tmp.path().join("blocked");
    std::fs::write(&blocked_path, "not a directory").unwrap();
    let store = SecretStore::new(&blocked_path, true);
    let mut channels: ChannelsConfig = serde_json::from_value(serde_json::json!({
        "cli": true,
        "dingtalk_instances": [{
            "id": "ops",
            "client_id": "dingtalk-client",
            "client_secret": "dingtalk-secret"
        }]
    }))
    .unwrap();

    let err = encrypt_channel_secrets(&store, &mut channels).unwrap_err().to_string();

    assert!(
        err.contains(
            "Failed to encrypt config.channels_config.dingtalk_instances.ops.client_secret"
        )
    );
    assert_eq!(channels.dingtalk_instances[0].config.client_secret, "dingtalk-secret");
}

#[test]
fn channel_secret_isolation_preserves_ciphertext_and_healthy_channels() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SecretStore::new(tmp.path(), true);
    let healthy = store.encrypt("healthy-token").unwrap();
    let mut channels: ChannelsConfig = serde_json::from_value(serde_json::json!({
        "cli": true,
        "qq": {"app_id": "fixture", "app_secret": healthy},
        "dingtalk": {"client_id": "fixture", "client_secret": "enc2:not-hex"},
        "instance_default_projects": {"dingtalk:default": "project"}
    }))
    .unwrap();
    super::decrypt_channel_secrets_isolated(&store, &mut channels).unwrap();
    assert!(channels.unavailable_channels.contains("dingtalk:default"));
    assert_eq!(channels.dingtalk.as_ref().unwrap().client_secret, "enc2:not-hex");
    assert_eq!(channels.qq.as_ref().unwrap().app_secret, "healthy-token");
    channels.validate_instance_default_projects().unwrap();
    let available = channels.available_channels();
    assert!(available.dingtalk.is_none());
    assert!(available.qq.is_some());
    encrypt_channel_secrets(&store, &mut channels).unwrap();
    let persisted = serde_json::to_value(&channels).unwrap();
    assert_eq!(persisted["dingtalk"]["client_secret"], "enc2:not-hex");
    assert!(persisted.get("unavailable_channels").is_none());
}

#[test]
fn channel_secret_isolation_disables_only_failed_named_instance_and_recovers() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SecretStore::new(tmp.path(), true);
    let original_secret = store.encrypt("valid-secret").unwrap();
    let mut channels: ChannelsConfig = serde_json::from_value(serde_json::json!({
        "cli": true,
        "feishu_instances": [
            {"id":"broken", "app_id":"fixture", "app_secret":original_secret,
             "encrypt_key":"enc2:not-hex"},
            {"id":"healthy", "app_id":"fixture", "app_secret":"plain-secret"}
        ]
    }))
    .unwrap();
    super::decrypt_channel_secrets_isolated(&store, &mut channels).unwrap();
    assert_eq!(channels.feishu_instances[0].config.app_secret, original_secret);
    let available = channels.available_channels();
    assert_eq!(available.feishu_instances.len(), 1);
    assert_eq!(available.feishu_instances[0].id, "healthy");
    channels.feishu_instances[0].config.encrypt_key = None;
    super::decrypt_channel_secrets_isolated(&store, &mut channels).unwrap();
    assert!(channels.unavailable_channels.is_empty());
    assert_eq!(channels.available_channels().feishu_instances.len(), 2);
}

#[test]
fn wecom_delivery_webhook_encrypts_and_round_trips() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SecretStore::new(tmp.path(), true);
    let mut channels: ChannelsConfig = serde_json::from_value(serde_json::json!({
        "cli": true, "wecom_webhook": {"webhook_url": "https://example.invalid/hook?key=fixture"}
    }))
    .unwrap();
    encrypt_channel_secrets(&store, &mut channels).unwrap();
    let persisted = serde_json::to_value(&channels).unwrap();
    assert!(
        persisted["wecom_webhook"]["webhook_url"].as_str().is_some_and(SecretStore::is_encrypted)
    );
    assert!(!persisted.to_string().contains("key=fixture"));
    decrypt_channel_secrets(&store, &mut channels).unwrap();
    assert_eq!(
        serde_json::to_value(channels).unwrap()["wecom_webhook"]["webhook_url"],
        "https://example.invalid/hook?key=fixture"
    );
}

#[test]
fn wecom_delivery_corrupt_ciphertext_isolates_only_its_own_channel() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SecretStore::new(tmp.path(), true);
    for failed in ["wecom", "wecom_webhook"] {
        let mut value = serde_json::json!({
            "cli": true,
            "wecom": {"bot_id": "bot", "secret": "healthy-secret"},
            "wecom_webhook": {"webhook_url": "https://example.invalid/?key=healthy"}
        });
        let field = if failed == "wecom" { "secret" } else { "webhook_url" };
        value[failed][field] = "enc2:not-hex".into();
        let mut channels: ChannelsConfig = serde_json::from_value(value).unwrap();
        encrypt_channel_secrets(&store, &mut channels).unwrap();
        super::decrypt_channel_secrets_isolated(&store, &mut channels).unwrap();
        assert_eq!(
            channels.unavailable_channels,
            std::collections::BTreeSet::from([format!("{failed}:default")])
        );
        assert_eq!(serde_json::to_value(&channels).unwrap()[failed][field], "enc2:not-hex");
        let available = serde_json::to_value(channels.available_channels()).unwrap();
        assert!(available[failed].is_null());
        let healthy = if failed == "wecom" { "wecom_webhook" } else { "wecom" };
        assert!(available[healthy].is_object());
    }
}

#[test]
fn wecom_delivery_webhook_rejects_masked_placeholders_before_storage() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SecretStore::new(tmp.path(), true);
    for placeholder in ["***MASKED***", "********"] {
        let mut channels: ChannelsConfig = serde_json::from_value(serde_json::json!({
            "cli": true, "wecom_webhook": {"webhook_url": placeholder}
        }))
        .unwrap();
        let error = encrypt_channel_secrets(&store, &mut channels).unwrap_err();
        assert!(!error.to_string().contains(placeholder));
        super::decrypt_channel_secrets_isolated(&store, &mut channels).unwrap();
        assert!(channels.unavailable_channels.contains("wecom_webhook:default"));
        assert!(
            serde_json::to_value(channels.available_channels()).unwrap()["wecom_webhook"].is_null()
        );
    }
}

#[test]
fn wecom_delivery_foreign_key_isolated_and_recovers_after_replacement() {
    let tmp = tempfile::tempdir().unwrap();
    let other_tmp = tempfile::tempdir().unwrap();
    let store = SecretStore::new(tmp.path(), true);
    let other_store = SecretStore::new(other_tmp.path(), true);
    let foreign = other_store.encrypt("https://example.invalid/?key=foreign").unwrap();
    let mut channels: ChannelsConfig = serde_json::from_value(serde_json::json!({
        "cli": true,
        "wecom": {"bot_id": "bot", "secret": store.encrypt("healthy-secret").unwrap()},
        "wecom_webhook": {"webhook_url": foreign}
    }))
    .unwrap();
    super::decrypt_channel_secrets_isolated(&store, &mut channels).unwrap();
    assert!(channels.unavailable_channels.contains("wecom_webhook:default"));
    assert_eq!(channels.wecom.as_ref().unwrap().secret, "healthy-secret");
    assert_eq!(channels.wecom_webhook.as_ref().unwrap().webhook_url, foreign);
    channels.wecom_webhook.as_mut().unwrap().webhook_url =
        store.encrypt("https://example.invalid/?key=repaired").unwrap();
    super::decrypt_channel_secrets_isolated(&store, &mut channels).unwrap();
    assert!(channels.unavailable_channels.is_empty());
    assert_eq!(
        channels.available_channels().wecom_webhook.unwrap().webhook_url,
        "https://example.invalid/?key=repaired"
    );
}

#[test]
fn named_qq_wecom_wechat_credentials_restore_by_id_and_remain_encrypted() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SecretStore::new(tmp.path(), true);
    for (key, field, mut fields) in [
        (
            "qq_instances",
            "app_secret",
            serde_json::json!({"app_id": "qq", "receive_mode": "websocket"}),
        ),
        ("wecom_instances", "secret", serde_json::json!({"bot_id": "wecom"})),
        ("wechat_instances", "bot_token", serde_json::json!({})),
    ] {
        fields["id"] = "one".into();
        fields[field] = "fixture-one".into();
        let mut second = fields.clone();
        second["id"] = "two".into();
        second[field] = "fixture-two".into();
        let mut input = serde_json::json!({"cli": true});
        input[key] = serde_json::json!([fields, second]);
        let current: ChannelsConfig = serde_json::from_value(input.clone()).unwrap();
        let instances = input[key].as_array_mut().unwrap();
        instances.reverse();
        for instance in instances {
            instance[field] = "***MASKED***".into();
        }
        let mut next: ChannelsConfig = serde_json::from_value(input).unwrap();
        super::restore_masked_channel_credentials(&mut next, &current);
        encrypt_channel_secrets(&store, &mut next).unwrap();
        let encrypted = serde_json::to_value(&next).unwrap();
        assert!(SecretStore::is_encrypted(encrypted[key][0][field].as_str().unwrap()));
        assert!(SecretStore::is_encrypted(encrypted[key][1][field].as_str().unwrap()));
        super::decrypt_channel_secrets_isolated(&store, &mut next).unwrap();
        let decrypted = serde_json::to_value(next).unwrap();
        assert_eq!(decrypted[key][0][field], "fixture-two");
        assert_eq!(decrypted[key][1][field], "fixture-one");
    }
}
