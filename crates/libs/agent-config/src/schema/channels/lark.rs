pub use config_channel_services::lark::*;

use crate::traits::ChannelConfig;

impl ChannelConfig for FeishuConfig {
    fn name() -> &'static str {
        "Feishu"
    }
    fn desc() -> &'static str {
        "Feishu Bot"
    }
}
