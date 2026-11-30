//! 处理渠道设置子模块的状态变更、字段转换和持久化。

use crate::state::ChannelsSettingsState;
use std::collections::BTreeSet;
#[cfg(not(target_arch = "wasm32"))]
use config_channel_services::EmailConfig;
use config_channel_services::{DingTalkInstanceConfig, FeishuInstanceConfig, QQConfig, QQReceiveMode, WeChatConfig, WeComConfig};
use config_channel_types::WebhookConfig;
use config_channels::DEFAULT_CHANNEL_INSTANCE_ID;

use super::helpers::{default_dingtalk_config, default_feishu_config};

/// 处理 `toggle_enabled` 对应的用户输入、异步结果或状态转换。
///
/// 参数来自已匹配的消息载荷或当前设置状态，函数只在当前消息边界内产生状态变更。
pub(super) fn toggle_enabled(app: &mut ChannelsSettingsState, channel: &str, enabled: bool) {
    match channel {
        "webhook" => {
            app.webhook =
                enabled.then_some(WebhookConfig { port: 8787, secret: None })
        }
        #[cfg(not(target_arch = "wasm32"))]
        "email" => app.email = enabled.then(EmailConfig::default),
        "feishu" => {
            if enabled {
                app.feishu.get_or_insert_with(default_feishu_config);
            } else {
                app.feishu = None;
                app.feishu_instances.clear();
            }
        }
        "dingtalk" => {
            if enabled {
                app.dingtalk.get_or_insert_with(default_dingtalk_config);
            } else {
                app.dingtalk = None;
                app.dingtalk_instances.clear();
            }
        }
        "qq" => {
            app.qq = enabled.then(|| QQConfig {
                app_id: String::new(),
                app_secret: String::new(),
                allowed_users: Vec::new(),
                receive_mode: QQReceiveMode::Webhook,
            });
            if !enabled {
                app.qq_instances.clear();
            }
        }
        "wecom" => {
            app.wecom =
                enabled.then(|| WeComConfig { bot_id: String::new(), secret: String::new() });
            if !enabled {
                app.wecom_instances.retain(|instance| WeComConfig::is_cron_instance(&instance.id));
            }
        }
        "wechat" => {
            app.wechat = enabled.then(|| WeChatConfig {
                bot_token: String::new(),
                base_url: config_channel_services::DEFAULT_WECHAT_BASE_URL.to_string(),
            });
            if !enabled {
                app.wechat_instances.clear();
            }
        }
        _ => {}
    }
}

fn next_instance_id<'a>(
    has_legacy_instance: bool,
    instance_ids: impl Iterator<Item = &'a str>,
) -> String {
    let mut used = BTreeSet::new();
    if has_legacy_instance {
        used.insert(DEFAULT_CHANNEL_INSTANCE_ID.to_string());
    }
    for id in instance_ids {
        used.insert(id.to_string());
    }

    for candidate in 1.. {
        let id = candidate.to_string();
        if !used.contains(&id) {
            return id;
        }
    }

    unreachable!("unbounded channel instance id search should return");
}

pub(super) fn add_channel_instance(app: &mut ChannelsSettingsState, channel: &str) {
    match channel {
        "feishu" => {
            let id = next_instance_id(
                app.feishu.is_some(),
                app.feishu_instances.iter().map(|instance| instance.id.as_str()),
            );
            app
                .feishu_instances
                .push(FeishuInstanceConfig { id, config: default_feishu_config() });
        }
        "dingtalk" => {
            let id = next_instance_id(
                app.dingtalk.is_some(),
                app
                    .dingtalk_instances
                    .iter()
                    .map(|instance| instance.id.as_str()),
            );
            app
                .dingtalk_instances
                .push(DingTalkInstanceConfig { id, config: default_dingtalk_config() });
        }
        "qq" => {
            let id = next_instance_id(
                app.qq.is_some(),
                app.qq_instances.iter().map(|instance| instance.id.as_str()),
            );
            let config = QQConfig {
                app_id: String::new(),
                app_secret: String::new(),
                allowed_users: Vec::new(),
                receive_mode: QQReceiveMode::Websocket,
            };
            app.qq_instances.push(config_channel_services::QQInstanceConfig { id, config });
        }
        "wecom" => {
            let id = next_instance_id(
                app.wecom.is_some(),
                app.wecom_instances.iter().map(|instance| instance.id.as_str()),
            );
            let config = WeComConfig { bot_id: String::new(), secret: String::new() };
            app.wecom_instances.push(config_channel_services::WeComInstanceConfig { id, config });
        }
        "wechat" => {
            let id = next_instance_id(
                app.wechat.is_some(),
                app.wechat_instances.iter().map(|instance| instance.id.as_str()),
            );
            let config = WeChatConfig {
                bot_token: String::new(),
                base_url: config_channel_services::DEFAULT_WECHAT_BASE_URL.to_owned(),
            };
            app.wechat_instances.push(config_channel_services::WeChatInstanceConfig { id, config });
        }
        _ => (),
    }
}

pub(super) fn remove_channel_instance(app: &mut ChannelsSettingsState, channel: &str, index: usize) {
    match channel {
        "feishu" => {
            if index < app.feishu_instances.len() {
                app.feishu_instances.remove(index);
            }
        }
        "dingtalk" => {
            if index < app.dingtalk_instances.len() {
                app.dingtalk_instances.remove(index);
            }
        }
        "qq" if index < app.qq_instances.len() => {
            app.qq_instances.remove(index);
        }
        "wecom" if index < app.wecom_instances.len() => {
            app.wecom_instances.remove(index);
        }
        "wechat" if index < app.wechat_instances.len() => {
            app.wechat_instances.remove(index);
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "toggles_tests.rs"]
mod toggles_tests;
