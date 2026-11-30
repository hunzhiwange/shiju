use crate::state::ChannelsSettingsState;
use super::changes::apply_instance_text_change;
use super::parse_comma_or_newline_list;
use super::helpers::{trim_to_option, set_group_reply_allowed};

/// 处理 `apply_text_change` 对应的用户输入、异步结果或状态转换。
///
/// 参数来自已匹配的消息载荷或当前设置状态，函数只在当前消息边界内产生状态变更。
pub(super) fn apply_text_change(app: &mut ChannelsSettingsState, key: &str, value: String) {
    if apply_instance_text_change(app, key, &value) {
        return;
    }

    match key {
        "webhook.secret" => {
            if let Some(cfg) = app.webhook.as_mut() {
                cfg.secret = trim_to_option(&value);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        "email.imap_host" => {
            if let Some(cfg) = app.email.as_mut() {
                cfg.imap_host = value;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        "email.imap_folder" => {
            if let Some(cfg) = app.email.as_mut() {
                cfg.imap_folder = value;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        "email.smtp_host" => {
            if let Some(cfg) = app.email.as_mut() {
                cfg.smtp_host = value;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        "email.username" => {
            if let Some(cfg) = app.email.as_mut() {
                cfg.username = value;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        "email.password" => {
            if let Some(cfg) = app.email.as_mut() {
                cfg.password = value;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        "email.from_address" => {
            if let Some(cfg) = app.email.as_mut() {
                cfg.from_address = value;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        "email.allowed_senders" => {
            if let Some(cfg) = app.email.as_mut() {
                cfg.allowed_senders = parse_comma_or_newline_list(&value);
            }
        }
        "feishu.app_id" => {
            if let Some(cfg) = app.feishu.as_mut() {
                cfg.app_id = value;
            }
        }
        "feishu.app_secret" => {
            if let Some(cfg) = app.feishu.as_mut() {
                cfg.app_secret = value;
            }
        }
        "feishu.encrypt_key" => {
            if let Some(cfg) = app.feishu.as_mut() {
                cfg.encrypt_key = trim_to_option(&value);
            }
        }
        "feishu.verification_token" => {
            if let Some(cfg) = app.feishu.as_mut() {
                cfg.verification_token = trim_to_option(&value);
            }
        }
        "feishu.allowed_users" => {
            if let Some(cfg) = app.feishu.as_mut() {
                cfg.allowed_users = parse_comma_or_newline_list(&value);
            }
        }
        "feishu.group_reply.allowed_sender_ids" => {
            if let Some(cfg) = app.feishu.as_mut() {
                set_group_reply_allowed(&mut cfg.group_reply, &value);
            }
        }
        "dingtalk.client_id" => {
            if let Some(cfg) = app.dingtalk.as_mut() {
                cfg.client_id = value;
            }
        }
        "dingtalk.client_secret" => {
            if let Some(cfg) = app.dingtalk.as_mut() {
                cfg.client_secret = value;
            }
        }
        "dingtalk.allowed_users" => {
            if let Some(cfg) = app.dingtalk.as_mut() {
                cfg.allowed_users = parse_comma_or_newline_list(&value);
            }
        }
        "qq.app_id" => {
            if let Some(cfg) = app.qq.as_mut() {
                cfg.app_id = value;
            }
        }
        "qq.app_secret" => {
            if let Some(cfg) = app.qq.as_mut() {
                cfg.app_secret = value;
            }
        }
        "qq.allowed_users" => {
            if let Some(cfg) = app.qq.as_mut() {
                cfg.allowed_users = parse_comma_or_newline_list(&value);
            }
        }
        "wecom.bot_id" => {
            if let Some(cfg) = app.wecom.as_mut() {
                cfg.bot_id = value;
            }
        }
        "wecom.secret" => {
            if let Some(cfg) = app.wecom.as_mut() {
                cfg.secret = value;
            }
        }
        "wechat.bot_token" => {
            if let Some(cfg) = app.wechat.as_mut() {
                cfg.bot_token = value;
            }
        }
        "wechat.base_url" => {
            if let Some(cfg) = app.wechat.as_mut() {
                cfg.base_url = value;
            }
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "changes_tests.rs"]
mod changes_tests;
