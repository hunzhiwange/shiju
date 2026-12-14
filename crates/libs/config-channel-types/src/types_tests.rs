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

#[test]
fn group_reply_mode_serializes_and_reports_mention_requirement() {
    assert!(GroupReplyMode::MentionOnly.requires_mention());
    assert!(!GroupReplyMode::AllMessages.requires_mention());
    assert_eq!(serde_json::to_value(GroupReplyMode::MentionOnly).unwrap(), "mention_only");
}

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
