use super::*;

#[test]
fn webhook_memory_key_is_unique() {
    let key1 = webhook_memory_key();
    let key2 = webhook_memory_key();

    assert!(key1.starts_with("webhook_msg_"));
    assert!(key2.starts_with("webhook_msg_"));

    assert_ne!(key1, key2);
}

#[test]
fn qq_memory_key_includes_sender_and_message_id() {
    let msg = channel_types::ChannelMessage {
        instance_id: "default".to_string(),
        id: "msg-123".into(),
        sender: "user_openid".into(),
        reply_target: "user:user_openid".into(),
        content: "hello".into(),
        channel: "qq".into(),
        timestamp: 1,
        thread_ts: Some("msg-123".into()),
    };

    let key = qq_memory_key(&msg);
    assert_eq!(key, "qq_user_openid_msg-123");
}
