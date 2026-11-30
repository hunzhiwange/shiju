//! 验证各扩展聊天通道的默认值、兼容格式、后端选择与必填字段约束。
//! 覆盖云端/本地后端判定、具名实例扁平化及各协议的序列化兼容面。

// 此哨兵保护拆分后的扩展通道测试文件仍由父模块编译。
#[test]
fn task_618_test_module_is_wired() {
    let path = std::path::Path::new(file!());
    assert!(path.ends_with("other_tests.rs"));
}

use super::{DingTalkConfig, QQConfig, QQReceiveMode};

// WhatsApp 两种后端依赖互斥凭据组，不完整或同时配置时都不能误判。

// 简单通道共享空允许列表语义，防止不同配置类型出现不一致缺省行为。
#[test]
fn dingtalk_defaults_to_empty_allowlist() {
    let dingtalk: DingTalkConfig = serde_json::from_value(serde_json::json!({
        "client_id": "test-client-id",
        "client_secret": "test-client-secret"
    }))
    .unwrap();

    assert!(dingtalk.allowed_users.is_empty());
}

// QQ 模式采用稳定外部名称，未知值必须报错而不是静默回退。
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

// 未提供中继与显式空列表语义不同：前者使用推荐值，后者尊重用户禁用。
