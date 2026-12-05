//! 处理渠道设置子模块的状态变更、字段转换和持久化。

use super::parse_comma_or_newline_list;
use config_channel_types::{GroupReplyConfig, GroupReplyMode};
use config_channel_services::{DingTalkConfig, FeishuConfig, LarkReceiveMode, QQReceiveMode};

pub(super) fn default_feishu_config() -> FeishuConfig {
    FeishuConfig {
        app_id: String::new(),
        app_secret: String::new(),
        encrypt_key: None,
        verification_token: None,
        allowed_users: Vec::new(),
        group_reply: None,
        receive_mode: LarkReceiveMode::Websocket,
        port: None,
        draft_update_interval_ms: 3000,
        max_draft_edits: 20,
    }
}

pub(super) fn default_dingtalk_config() -> DingTalkConfig {
    DingTalkConfig {
        client_id: String::new(),
        client_secret: String::new(),
        allowed_users: Vec::new(),
    }
}

#[cfg(test)]
#[path = "helpers_tests.rs"]
mod helpers_tests;

/// 返回 `None` 表示输入为空或当前状态不需要生成后续值。
pub(super) fn trim_to_option(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
}

pub(super) fn parse_receive_mode(value: &str) -> LarkReceiveMode {
    match value.trim().to_ascii_lowercase().as_str() {
        "webhook" => LarkReceiveMode::Webhook,
        _ => LarkReceiveMode::Websocket,
    }
}

pub(super) fn parse_qq_receive_mode(value: &str) -> QQReceiveMode {
    match value.trim().to_ascii_lowercase().as_str() {
        "websocket" => QQReceiveMode::Websocket,
        _ => QQReceiveMode::Webhook,
    }
}

pub(super) fn set_group_reply_mode(group_reply: &mut Option<GroupReplyConfig>, value: &str) {
    let mode = match value.trim().to_ascii_lowercase().as_str() {
        "mention_only" => Some(GroupReplyMode::MentionOnly),
        _ => Some(GroupReplyMode::AllMessages),
    };
    let config = group_reply.get_or_insert_with(GroupReplyConfig::default);
    config.mode = mode;
}

pub(super) fn set_group_reply_allowed(group_reply: &mut Option<GroupReplyConfig>, value: &str) {
    let config = group_reply.get_or_insert_with(GroupReplyConfig::default);
    config.allowed_sender_ids = parse_comma_or_newline_list(value);
}
