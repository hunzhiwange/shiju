use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    use serde_json::json;

    #[test]
    fn test_name() {
        let ch = QQChannel::new("id".into(), "secret".into(), vec![]);
        assert_eq!(ch.name(), "qq");
    }

    #[test]
    fn test_user_allowed_wildcard() {
        let ch = QQChannel::new("id".into(), "secret".into(), vec!["*".into()]);
        assert!(ch.is_user_allowed("anyone"));
    }

    #[test]
    fn test_user_allowed_specific() {
        let ch = QQChannel::new("id".into(), "secret".into(), vec!["user123".into()]);
        assert!(ch.is_user_allowed("user123"));
        assert!(!ch.is_user_allowed("other"));
    }

    #[test]
    fn test_user_denied_empty() {
        let ch = QQChannel::new("id".into(), "secret".into(), vec![]);
        assert!(!ch.is_user_allowed("anyone"));
    }

    #[tokio::test]
    async fn test_dedup() {
        let ch = QQChannel::new("id".into(), "secret".into(), vec![]);
        assert!(!ch.is_duplicate("msg1").await);
        assert!(ch.is_duplicate("msg1").await);
        assert!(!ch.is_duplicate("msg2").await);
    }

    #[tokio::test]
    async fn test_dedup_empty_id() {
        let ch = QQChannel::new("id".into(), "secret".into(), vec![]);
        assert!(!ch.is_duplicate("").await);
        assert!(!ch.is_duplicate("").await);
    }

    #[tokio::test]
    async fn dedup_at_capacity_prunes_half_before_recording_new_message() {
        let ch = QQChannel::new("id".into(), "secret".into(), vec![]);
        {
            let mut dedup = ch.dedup.write().await;
            dedup.extend((0..DEDUP_CAPACITY).map(|index| format!("msg-{index}")));
        }

        assert!(!ch.is_duplicate("overflow-message").await);

        let dedup = ch.dedup.read().await;
        assert_eq!(dedup.len(), DEDUP_CAPACITY / 2 + 1);
        assert!(dedup.contains("overflow-message"));
    }

    #[test]
    fn test_config_serde() {
        let toml_str = r#"
    app_id = "12345"
    app_secret = "secret_abc"
    allowed_users = ["user1"]
    "#;
        let config: config_channel_services::QQConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(config.app_id, "12345");
        assert_eq!(config.app_secret, "secret_abc");
        assert_eq!(config.allowed_users, vec!["user1"]);
        assert_eq!(config.receive_mode, config_channel_services::QQReceiveMode::Webhook);
    }

    #[test]
    fn test_build_webhook_validation_response() {
        let ch = QQChannel::new("11111111".into(), "DG5g3B4j9X2KOErG".into(), vec!["*".into()]);
        let payload = json!({
            "op": 13,
            "d": {
                "plain_token": "Arq0D5A61EgUu4OxUvOp",
                "event_ts": "1725442341"
            }
        });

        let response =
            ch.build_webhook_validation_response(&payload).expect("validation response expected");

        assert_eq!(response["plain_token"], "Arq0D5A61EgUu4OxUvOp");
        assert_eq!(
            response["signature"],
            "87befc99c42c651b3aac0278e71ada338433ae26fcb24307bdc5ad38c1adc2d01bcfcadc0842edac85e85205028a1132afe09280305f13aa6909ffc2d652c706"
        );
    }

    #[tokio::test]
    async fn test_parse_webhook_payload_c2c_event() {
        let ch = QQChannel::new("id".into(), "secret".into(), vec!["user_open_1".into()]);
        let payload = json!({
            "op": 0,
            "t": "C2C_MESSAGE_CREATE",
            "d": {
                "id": "msg-1",
                "content": "hello webhook",
                "author": {
                    "id": "author-1",
                    "user_openid": "user_open_1"
                }
            }
        });

        let messages = ch.parse_webhook_payload(&payload).await;
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].sender, "user_open_1");
        assert_eq!(messages[0].reply_target, "user:user_open_1");
        assert_eq!(messages[0].thread_ts.as_deref(), Some("msg-1"));
    }

    #[tokio::test]
    async fn test_parse_webhook_payload_deduplicates_by_message_id() {
        let ch = QQChannel::new("id".into(), "secret".into(), vec!["user_open_1".into()]);
        let payload = json!({
            "op": 0,
            "t": "C2C_MESSAGE_CREATE",
            "d": {
                "id": "msg-dup",
                "content": "hello webhook",
                "author": {
                    "id": "author-1",
                    "user_openid": "user_open_1"
                }
            }
        });

        let first = ch.parse_webhook_payload(&payload).await;
        let second = ch.parse_webhook_payload(&payload).await;
        assert_eq!(first.len(), 1);
        assert!(second.is_empty());
    }

    #[test]
    fn test_compose_message_content_text_only() {
        let payload = json!({
            "content": "  hello world  "
        });

        assert_eq!(compose_message_content(&payload), Some("hello world".to_string()));
    }

    #[test]
    fn test_compose_message_content_attachment_only_image() {
        let payload = json!({
            "content": "   ",
            "attachments": [
                {
                    "content_type": "image/jpg",
                    "url": "https://cdn.example.com/a.jpg"
                }
            ]
        });

        assert_eq!(
            compose_message_content(&payload),
            Some("[IMAGE:https://cdn.example.com/a.jpg]".to_string())
        );
    }

    #[test]
    fn test_compose_message_content_text_and_image_attachments() {
        let payload = json!({
            "content": "Here is an image",
            "attachments": [
                {
                    "content_type": "image/png",
                    "url": "https://cdn.example.com/a.png"
                },
                {
                    "filename": "b.jpeg",
                    "url": "https://cdn.example.com/b.jpeg"
                }
            ]
        });

        assert_eq!(
                compose_message_content(&payload),
                Some(
                    "Here is an image\n\n[IMAGE:https://cdn.example.com/a.png]\n[IMAGE:https://cdn.example.com/b.jpeg]"
                        .to_string()
                )
            );
    }

    #[test]
    fn test_compose_message_content_ignores_non_image_attachments() {
        let payload = json!({
            "content": "text",
            "attachments": [
                {
                    "content_type": "application/pdf",
                    "url": "https://cdn.example.com/a.pdf"
                }
            ]
        });

        assert_eq!(compose_message_content(&payload), Some("text".to_string()));
    }

    #[test]
    fn test_compose_message_content_drops_empty_without_valid_attachments() {
        let payload = json!({
            "content": "   ",
            "attachments": [
                {
                    "content_type": "application/pdf",
                    "url": "https://cdn.example.com/a.pdf"
                },
                {
                    "content_type": "image/png",
                    "url": "   "
                }
            ]
        });

        assert_eq!(compose_message_content(&payload), None);
    }

    #[test]
    fn test_parse_outgoing_content_extracts_remote_image_markers() {
        let input = "hello\n[IMAGE:https://cdn.example.com/a.png]\n[IMAGE:http://cdn.example.com/b.jpg]\nbye";
        let (text, images) = parse_outgoing_content(input);

        assert_eq!(text, "hello\nbye");
        assert_eq!(
            images,
            vec![
                "https://cdn.example.com/a.png".to_string(),
                "http://cdn.example.com/b.jpg".to_string()
            ]
        );
    }

    #[test]
    fn test_parse_outgoing_content_keeps_non_remote_image_marker_as_text() {
        let input = "[IMAGE:/tmp/a.png]\nhello";
        let (text, images) = parse_outgoing_content(input);

        assert_eq!(text, "[IMAGE:/tmp/a.png]\nhello");
        assert!(images.is_empty());
    }

    #[test]
    fn test_build_text_message_body_with_passive_fields() {
        let body = build_text_message_body("hello", Some("msg-123"), 2).expect("text body");
        assert_eq!(
            body,
            json!({
                "content": "hello",
                "msg_type": 0,
                "msg_id": "msg-123",
                "msg_seq": 2
            })
        );
    }

    #[test]
    fn test_build_media_message_body_with_passive_fields() {
        let body = build_media_message_body("file-info-abc", Some("msg-123"), 3);
        assert_eq!(
            body,
            json!({
                "content": " ",
                "msg_type": 7,
                "media": {
                    "file_info": "file-info-abc"
                },
                "msg_id": "msg-123",
                "msg_seq": 3
            })
        );
    }
}
