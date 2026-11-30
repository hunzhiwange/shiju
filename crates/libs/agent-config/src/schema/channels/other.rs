//! 钉钉与 QQ 配置的展示元数据。

pub use config_channel_services::other::*;

use crate::traits::ChannelConfig;

/// 为钉钉 Stream Mode 渠道配置提供展示名称和说明。
impl ChannelConfig for DingTalkConfig {
    fn name() -> &'static str {
        "DingTalk"
    }
    fn desc() -> &'static str {
        "DingTalk Stream Mode"
    }
}

/// 为 QQ 官方机器人渠道配置提供展示名称和说明。
impl ChannelConfig for QQConfig {
    fn name() -> &'static str {
        "QQ Official"
    }
    fn desc() -> &'static str {
        "Tencent QQ Bot"
    }
}
