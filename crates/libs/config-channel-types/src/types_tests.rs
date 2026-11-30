//! 验证通用聊天通道类型的序列化格式及群聊回复配置优先级。
//! 重点保护新旧群聊字段的覆盖顺序，以及各通道共享的缺省行为。

// 此哨兵保护拆分后的通用类型测试文件仍由父模块编译。
#[test]
fn task_619_test_module_is_wired() {
    let path = std::path::Path::new(file!());
    assert!(path.ends_with("types_tests.rs"));
}

use super::{
    GroupReplyConfig, GroupReplyMode,
    WebhookConfig, clone_group_reply_allowed_sender_ids,
    resolve_group_reply_mode,
};

// 流式模式的外部名称是持久化契约，空配置必须保持关闭以避免意外编辑消息。

#[test]
fn group_reply_mode_serializes_and_reports_mention_requirement() {
    assert!(GroupReplyMode::MentionOnly.requires_mention());
    assert!(!GroupReplyMode::AllMessages.requires_mention());
    assert_eq!(serde_json::to_value(GroupReplyMode::MentionOnly).unwrap(), "mention_only");
}

// 统一解析顺序为新群聊配置、旧字段、通道默认值，兼容层不可反向覆盖新值。
#[test]
fn resolve_group_reply_mode_prefers_group_config_then_legacy_then_default() {
    let group_reply =
        GroupReplyConfig { mode: Some(GroupReplyMode::AllMessages), allowed_sender_ids: vec![] };

    assert_eq!(
        resolve_group_reply_mode(Some(&group_reply), Some(true), GroupReplyMode::MentionOnly),
        GroupReplyMode::AllMessages
    );
    assert_eq!(
        resolve_group_reply_mode(None, Some(true), GroupReplyMode::AllMessages),
        GroupReplyMode::MentionOnly
    );
    assert_eq!(
        resolve_group_reply_mode(None, Some(false), GroupReplyMode::MentionOnly),
        GroupReplyMode::AllMessages
    );
    assert_eq!(
        resolve_group_reply_mode(None, None, GroupReplyMode::MentionOnly),
        GroupReplyMode::MentionOnly
    );
}

// 允许发送者列表应复制为独立所有权；缺省配置统一返回空列表。
#[test]
fn clone_group_reply_allowed_sender_ids_clones_or_returns_empty() {
    let group_reply = GroupReplyConfig {
        mode: None,
        allowed_sender_ids: vec!["alice".to_string(), "bob".to_string()],
    };

    assert_eq!(
        clone_group_reply_allowed_sender_ids(Some(&group_reply)),
        vec!["alice".to_string(), "bob".to_string()]
    );
    assert!(clone_group_reply_allowed_sender_ids(None).is_empty());
}

// 各通道使用相同优先级规则，但保留自身旧字段和默认回复策略。

// 简单 Webhook 与 iMessage 配置用于确认共享文件中的非群聊类型仍能稳定读取。
#[test]
fn webhook_deserializes_simple_fields() {
    let webhook: WebhookConfig = serde_json::from_value(serde_json::json!({
        "port": 8080,
        "secret": "secret"
    }))
    .unwrap();

    assert_eq!(webhook.port, 8080);
    assert_eq!(webhook.secret.as_deref(), Some("secret"));
}
