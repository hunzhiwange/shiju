#[test]
fn task_618_test_module_is_wired() {
    let path = std::path::Path::new(file!());
    assert!(path.ends_with("other_tests.rs"));
}

use super::{DingTalkConfig, QQConfig, QQReceiveMode};

#[test]
fn dingtalk_defaults_to_empty_allowlist() {
    let dingtalk: DingTalkConfig = serde_json::from_value(serde_json::json!({
        "client_id": "test-client-id",
        "client_secret": "test-client-secret"
    }))
    .unwrap();

    assert!(dingtalk.allowed_users.is_empty());
}

#[test]
fn qq_receive_mode_defaults_renames_variants_and_rejects_unknown_values() {
    let default_config: QQConfig = serde_json::from_value(serde_json::json!({
        "app_id": "test-app-id",
        "app_secret": "test-app-secret"
    }))
    .unwrap();
    let websocket: QQConfig = serde_json::from_value(serde_json::json!({
        "app_id": "test-app-id",
        "app_secret": "test-app-secret",
        "receive_mode": "websocket"
    }))
    .unwrap();
    let invalid = serde_json::from_value::<QQConfig>(serde_json::json!({
        "app_id": "test-app-id",
        "app_secret": "test-app-secret",
        "receive_mode": "polling"
    }));

    assert_eq!(default_config.receive_mode, QQReceiveMode::Webhook);
    assert!(default_config.allowed_users.is_empty());
    assert_eq!(websocket.receive_mode, QQReceiveMode::Websocket);
    assert_eq!(serde_json::to_value(QQReceiveMode::Webhook).unwrap(), "webhook");
    assert!(invalid.is_err());
}
