#![allow(unused_imports, dead_code)]

// 验证频道及动态实例字段变更对配置状态的映射。
// 测试夹具围绕目标分支构造可控状态；跨模块行为由对应集成测试负责。

use super::*;
use super::super::changes::{apply_bool_change, apply_number_change, apply_receive_mode_change};
use crate::state::ChannelsSettingsState as App;
use super::super::toggles;
use config_channel_types::GroupReplyMode;
use config_channel_services::{
    DingTalkConfig, DingTalkInstanceConfig, FeishuConfig, FeishuInstanceConfig,
    LarkReceiveMode, QQReceiveMode,
};

fn app() -> App {
    App::default()
}

// 状态转换：覆盖交互前后的字段同步、选择关系与清理规则。
// 连续操作仍需保持模块不变量，并清除已经失效的瞬态反馈。
#[test]
fn channel_changes_apply_text_bool_number_and_modes() {
    let mut app = app();
    toggles::toggle_enabled(&mut app, "feishu", true);
    toggles::toggle_enabled(&mut app, "qq", true);
    toggles::toggle_enabled(&mut app, "webhook", true);

    apply_text_change(&mut app, "feishu.app_secret", "token".to_string());
    apply_text_change(&mut app, "feishu.group_reply.allowed_sender_ids", "u1,u2".to_string());
    apply_number_change(&mut app, "feishu.draft_update_interval_ms", 10);
    apply_number_change(&mut app, "webhook.port", 0);
    apply_receive_mode_change(&mut app, "qq.receive_mode", "websocket".to_string());

    let feishu = app.feishu.as_ref().expect("feishu enabled");
    assert_eq!(feishu.app_secret, "token");
    assert_eq!(
        feishu.group_reply.as_ref().expect("group reply").allowed_sender_ids,
        vec!["u1".to_string(), "u2".to_string()]
    );
    assert_eq!(feishu.draft_update_interval_ms, 100);
    assert_eq!(app.webhook.as_ref().expect("webhook").port, 1);
    assert_eq!(
        app.qq.as_ref().expect("qq").receive_mode,
        QQReceiveMode::Websocket
    );
}

// 数据边界：覆盖规范化、默认值以及相关状态字段的既定规则。
// 这里固定可观察结果，避免依赖处理过程中的临时实现细节。

#[test]
fn unknown_instance_fields_and_channel_keys_preserve_existing_values() {
    let mut app = app();
    toggles::add_channel_instance(&mut app, "feishu");
    app.feishu_instances[0].config.port = Some(8080);
    app.feishu_instances[0].config.receive_mode = LarkReceiveMode::Webhook;

    apply_number_change(&mut app, "feishu_instances.0.unknown", 1);
    apply_number_change(&mut app, "unknown.number", 1);
    apply_receive_mode_change(&mut app, "feishu_instances.0.unknown", "websocket".to_string());
    apply_receive_mode_change(&mut app, "unknown.mode", "websocket".to_string());
    apply_bool_change(&mut app, "unknown.flag", true);

    let feishu = &app.feishu_instances[0].config;
    assert_eq!(feishu.port, Some(8080));
    assert_eq!(feishu.receive_mode, LarkReceiveMode::Webhook);
}

// 状态转换：覆盖交互前后的字段同步、选择关系与清理规则。
// 连续操作仍需保持模块不变量，并清除已经失效的瞬态反馈。
#[test]
fn channel_number_changes_enforce_lower_and_upper_bounds() {
    let mut app = app();
    for channel in ["webhook", "feishu"] {
        toggles::toggle_enabled(&mut app, channel, true);
    }

    apply_number_change(&mut app, "feishu.draft_update_interval_ms", 0);
    apply_number_change(&mut app, "webhook.port", u32::MAX);
    apply_number_change(&mut app, "feishu.port", 0);
    apply_number_change(&mut app, "feishu.draft_update_interval_ms", 99);
    apply_number_change(&mut app, "feishu.max_draft_edits", 0);
    #[cfg(not(target_arch = "wasm32"))]
    {
        toggles::toggle_enabled(&mut app, "email", true);
        apply_number_change(&mut app, "email.imap_port", 0);
        apply_number_change(&mut app, "email.smtp_port", u32::MAX);
        apply_number_change(&mut app, "email.idle_timeout_secs", 1);
    }

    assert_eq!(app.webhook.as_ref().unwrap().port, u16::MAX);
    let feishu = app.feishu.as_ref().unwrap();
    assert_eq!(feishu.port, Some(1));
    assert_eq!(feishu.draft_update_interval_ms, 100);
    assert_eq!(feishu.max_draft_edits, 1);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let email = app.email.as_ref().unwrap();
        assert_eq!(email.imap_port, 1);
        assert_eq!(email.smtp_port, u16::MAX);
        assert_eq!(email.idle_timeout_secs, 60);
    }
}

#[test]
fn channel_receive_mode_changes_cover_group_and_transport_modes() {
    let mut app = app();
    for channel in ["feishu", "qq"] {
        toggles::toggle_enabled(&mut app, channel, true);
    }

    apply_receive_mode_change(&mut app, "feishu.group_reply.mode", "mention_only".to_string());
    assert_eq!(app.feishu.as_ref().unwrap().effective_group_reply_mode(), GroupReplyMode::MentionOnly);
    apply_receive_mode_change(&mut app, "feishu.receive_mode", "unknown".to_string());
    apply_receive_mode_change(&mut app, "qq.receive_mode", "unknown".to_string());

    assert_eq!(
        app.feishu.as_ref().unwrap().receive_mode,
        LarkReceiveMode::Websocket
    );
    assert_eq!(app.qq.as_ref().unwrap().receive_mode, QQReceiveMode::Webhook);
}

// 数据边界：覆盖规范化、默认值以及相关状态字段的既定规则。
// 这里固定可观察结果，避免依赖处理过程中的临时实现细节。
#[test]
fn instance_number_changes_clamp_feishu_port_to_valid_lower_bound() {
    let mut app = app();
    toggles::add_channel_instance(&mut app, "feishu");

    apply_number_change(&mut app, "feishu_instances.0.port", 0);
    apply_number_change(&mut app, "feishu_instances.0.draft_update_interval_ms", 100);

    let feishu = &app.feishu_instances[0].config;
    assert_eq!(feishu.port, Some(1));
    assert_eq!(feishu.draft_update_interval_ms, 100);
}
