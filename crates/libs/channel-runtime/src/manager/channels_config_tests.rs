use super::channels_config::collect_configured_channels;
use crate::ConfiguredChannel;
use agent_config::runtime_schema::Config;
#[cfg(feature = "channel-lark")]
use channel_types::{self as traits, Channel, SendMessage};
#[cfg(feature = "channel-lark")]
use std::sync::Arc;
use vw_api_transport::id::TenantScope;
use agent_config::runtime_schema::{
    DingTalkConfig, DingTalkInstanceConfig, EmailConfig, FeishuConfig, GroupReplyConfig,
    GroupReplyMode, LarkReceiveMode, QQConfig, QQReceiveMode,
};
#[cfg(feature = "channel-lark")]
use agent_config::runtime_schema::FeishuInstanceConfig;
use config_channel_services::{DEFAULT_WECHAT_BASE_URL, WeChatConfig, WeComConfig};

fn channel_names(channels: &[ConfiguredChannel]) -> Vec<&str> {
    channels.iter().map(|channel| channel.display_name.as_ref()).collect()
}

fn feishu_config() -> FeishuConfig {
    FeishuConfig {
        app_id: "feishu-app-id".to_string(),
        app_secret: "feishu-app-secret".to_string(),
        encrypt_key: None,
        verification_token: Some("verify".to_string()),
        allowed_users: vec!["user".to_string()],
        group_reply: None,
        receive_mode: LarkReceiveMode::Websocket,
        port: None,
        draft_update_interval_ms: 3000,
        max_draft_edits: 20,
    }
}

fn dingtalk_config() -> DingTalkConfig {
    DingTalkConfig {
        client_id: "ding-client".to_string(),
        client_secret: "ding-secret".to_string(),
        allowed_users: vec!["dingtalk-user".to_string()],
    }
}

#[test]
fn collect_configured_channels_returns_empty_for_default_config() {
    let config = Config::default();

    assert!(collect_configured_channels(&config, TenantScope::default(), "test").is_empty());
}

#[test]
fn collect_configured_channels_builds_wecom_only_with_complete_credentials() {
    let mut config = Config::default();
    config.channels_config.wecom =
        Some(WeComConfig { bot_id: "bot-id".to_string(), secret: "secret".to_string() });
    assert_eq!(channel_names(&collect_configured_channels(&config, TenantScope::default(), "test")), vec!["WeCom"]);

    config.channels_config.wecom.as_mut().unwrap().secret = " ".to_string();
    assert!(collect_configured_channels(&config, TenantScope::default(), "test").is_empty());
}

#[test]
fn collect_configured_channels_builds_wechat_only_with_trusted_complete_config() {
    let mut config = Config::default();
    config.channels_config.wechat = Some(WeChatConfig {
        bot_token: "bot-token".to_string(),
        base_url: DEFAULT_WECHAT_BASE_URL.to_string(),
    });
    assert_eq!(channel_names(&collect_configured_channels(&config, TenantScope::default(), "test")), vec!["WeChat"]);

    config.channels_config.wechat.as_mut().unwrap().base_url =
        "https://attacker.example".to_string();
    assert!(collect_configured_channels(&config, TenantScope::default(), "test").is_empty());
}

#[test]
fn collect_configured_channels_builds_email_and_dingtalk() {
    let mut config = Config::default();
    config.channels_config.email = Some(EmailConfig {
        imap_host: "imap.example.test".to_string(),
        imap_port: 993,
        imap_folder: "INBOX".to_string(),
        smtp_host: "smtp.example.test".to_string(),
        smtp_port: 465,
        smtp_tls: true,
        username: "bot@example.test".to_string(),
        password: "password".to_string(),
        from_address: "bot@example.test".to_string(),
        idle_timeout_secs: 30,
        allowed_senders: vec!["sender@example.test".to_string()],
    });
    config.channels_config.dingtalk = Some(DingTalkConfig {
        client_id: "ding-client".to_string(),
        client_secret: "ding-secret".to_string(),
        allowed_users: vec!["dingtalk-user".to_string()],
    });

    assert_eq!(
        channel_names(&collect_configured_channels(&config, TenantScope::default(), "test")),
        vec![
            "Email",
            "DingTalk",
        ]
    );
}

#[cfg(feature = "channel-lark")]
#[test]
fn collect_configured_channels_builds_feishu() {
    let mut config = Config::default();

    config.channels_config.feishu = Some(feishu_config());
    assert_eq!(channel_names(&collect_configured_channels(&config, TenantScope::default(), "test")), vec!["Feishu"]);
}

#[cfg(feature = "channel-lark")]
#[test]
fn collect_configured_channels_skips_blank_and_partial_feishu_credentials() {
    let mut config = Config::default();
    let mut blank_feishu = feishu_config();
    blank_feishu.app_id.clear();
    config.channels_config.feishu = Some(blank_feishu);
    config.channels_config.feishu_instances.push(FeishuInstanceConfig {
        id: "partial".to_string(),
        config: FeishuConfig { app_secret: "\t".to_string(), ..feishu_config() },
    });

    assert!(collect_configured_channels(&config, TenantScope::default(), "test").is_empty());
}

#[cfg(not(feature = "channel-lark"))]
#[test]
fn collect_configured_channels_skips_feishu_without_feature() {
    let mut config = Config::default();
    config.channels_config.feishu = Some(feishu_config());

    assert!(collect_configured_channels(&config, TenantScope::default(), "test").is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn collect_configured_channels_skips_instance_channels_when_profiles_invalid() {
    // 不安全的实例 id（包含 ':'）使 resolve_channel_instance_profiles 失败，
    // 进而跳过受 profile 校验保护的 DingTalk（含其命名实例）。
    let mut config = Config::default();
    config.channels_config.dingtalk = Some(dingtalk_config());
    config
        .channels_config
        .dingtalk_instances
        .push(DingTalkInstanceConfig { id: "bad:id".to_string(), config: dingtalk_config() });
    config.channels_config.email = Some(EmailConfig::default());

    assert_eq!(channel_names(&collect_configured_channels(&config, TenantScope::default(), "test")), vec!["Email"]);
}

#[test]
fn collect_configured_channels_skips_qq_webhook_mode_and_keeps_websocket_mode() {
    let mut config = Config::default();
    config.channels_config.qq = Some(QQConfig {
        app_id: "app".to_string(),
        app_secret: "secret".to_string(),
        allowed_users: vec!["user".to_string()],
        receive_mode: QQReceiveMode::Webhook,
    });
    assert!(collect_configured_channels(&config, TenantScope::default(), "test").is_empty());

    config.channels_config.qq = Some(QQConfig {
        app_id: "app".to_string(),
        app_secret: "secret".to_string(),
        allowed_users: vec!["user".to_string()],
        receive_mode: QQReceiveMode::Websocket,
    });
    let channels = collect_configured_channels(&config, TenantScope::default(), "test");

    assert_eq!(channels.len(), 1);
    assert_eq!(channels[0].display_name, "QQ");
}

#[cfg(feature = "channel-lark")]
#[tokio::test]
async fn channel_project_binding_factory_preserves_named_identity_in_inbound_messages() {
    let mut config = Config::default();
    config
        .channels_config
        .feishu_instances
        .push(FeishuInstanceConfig { id: "team".into(), config: feishu_config() });
    config
        .channels_config
        .dingtalk_instances
        .push(DingTalkInstanceConfig { id: "team".into(), config: dingtalk_config() });
    let channels = collect_configured_channels(&config, TenantScope::default(), "test");
    assert_eq!(channels.len(), 2);
    for configured in &channels {
        assert_eq!(configured.instance_id, "team");
        let message = traits::ChannelMessage {
            instance_id: "default".to_string(),
            id: "message".into(),
            sender: "sender".into(),
            reply_target: "chat".into(),
            content: "hello".into(),
            channel: configured.channel.name().to_string(),
            timestamp: 1,
            thread_ts: Some("thread".into()),
        };
        let channel_type = configured.channel.name().to_string();
        let mut configured = configured.clone();
        configured.channel = Arc::new(InboundFixture(message));
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        configured.listen(tx).await.unwrap();
        let message = rx.recv().await.unwrap();
        assert_eq!(message.instance_id, "team");
        assert_eq!(message.channel, channel_type);
        assert_eq!(message.reply_target, "chat");
        assert_eq!(message.thread_ts.as_deref(), Some("thread"));
        assert_eq!(message.content, "hello");
    }
}

#[cfg(feature = "channel-lark")]
struct InboundFixture(traits::ChannelMessage);

#[cfg(feature = "channel-lark")]
#[async_trait::async_trait]
impl Channel for InboundFixture {
    fn name(&self) -> &str {
        "feishu"
    }
    async fn send(&self, _: &SendMessage) -> anyhow::Result<()> {
        Ok(())
    }
    async fn listen(
        &self,
        tx: tokio::sync::mpsc::Sender<traits::ChannelMessage>,
    ) -> anyhow::Result<()> {
        tx.send(self.0.clone()).await?;
        Ok(())
    }
}

#[test]
fn unavailable_channel_credentials_are_not_instantiated() {
    let mut config = Config {
        channels_config: serde_json::from_value(serde_json::json!({
                "cli": true,
                "dingtalk": {"client_id":"healthy", "client_secret":"secret", "allowed_users":[]},
                "qq": {"app_id":"qq", "app_secret":"enc2:not-hex", "receive_mode":"websocket"}
            }))
            .unwrap(),
        ..Config::default()
    };
    config.channels_config.unavailable_channels.insert("qq:default".into());
    let channels = collect_configured_channels(&config, TenantScope::default(), "credential isolation test");
    let names = channel_names(&channels);
    assert!(names.contains(&"DingTalk"));
    assert!(!names.contains(&"QQ"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn named_qq_wecom_wechat_instances_start_with_separate_runtime_keys() {
    let config = Config {
        channels_config: serde_json::from_value(serde_json::json!({
                "cli": true,
                "qq_instances": [
                    {"id": "one", "app_id": "qq-one", "app_secret": "fixture", "receive_mode": "websocket"},
                    {"id": "two", "app_id": "qq-two", "app_secret": "fixture", "receive_mode": "websocket"},
                    {"id": "draft", "app_id": "", "app_secret": "", "receive_mode": "websocket"}
                ],
                "wecom_instances": [
                    {"id": "one", "bot_id": "wecom-one", "secret": "fixture"},
                    {"id": "two", "bot_id": "wecom-two", "secret": "fixture"}
                ],
                "wechat_instances": [
                    {"id": "one", "bot_token": "wechat-one"},
                    {"id": "two", "bot_token": "wechat-two"}
                ],
                "instance_default_projects": {"wecom:two": "project-two"}
            }))
            .unwrap(),
        ..Config::default()
    };
    let channels = collect_configured_channels(&config, TenantScope::default(), "test");
    let keys: Vec<_> = channels
        .iter()
        .map(|channel| format!("{}:{}", channel.channel.name(), channel.instance_id))
        .collect();
    assert_eq!(keys, ["qq:one", "qq:two", "wecom:one", "wecom:two", "wechat:one", "wechat:two"]);
}
