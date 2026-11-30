//! Webhook 配置的展示元数据。

pub use config_channel_types::*;

use crate::traits::ChannelConfig;

/// 为通用 Webhook 渠道配置提供展示元数据。
impl ChannelConfig for WebhookConfig {
    fn name() -> &'static str {
        "Webhook"
    }
    fn desc() -> &'static str {
        "HTTP endpoint"
    }
}
