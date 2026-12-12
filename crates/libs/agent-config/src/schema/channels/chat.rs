pub use config_channels::{ChannelsConfig, default_channel_message_timeout_secs};

use crate::traits::ChannelConfig;
use crate::traits::ConfigHandle;
use config_channel_services::other::QQReceiveMode;
use config_channel_services::WeChatConfig;
pub use config_channel_services::WeComConfig;

impl ChannelConfig for WeComConfig {
    fn name() -> &'static str {
        "WeCom"
    }

    fn desc() -> &'static str {
        "WeCom Bot"
    }
}

impl ChannelConfig for WeChatConfig {
    fn name() -> &'static str {
        "WeChat"
    }

    fn desc() -> &'static str {
        "WeChat Bot"
    }
}

pub trait ChannelsConfigExt {
    fn channels_except_webhook(&self) -> Vec<(Box<dyn ConfigHandle>, bool)>;

    fn channels(&self) -> Vec<(Box<dyn ConfigHandle>, bool)>;
}

impl ChannelsConfigExt for ChannelsConfig {
    #[rustfmt::skip]
    fn channels_except_webhook(&self) -> Vec<(Box<dyn ConfigHandle>, bool)> {
        let channels: Vec<(Box<dyn ConfigHandle>, bool)> = vec![
            #[cfg(not(target_arch = "wasm32"))]
            (
                Box::new(ConfigWrapper::new(self.email.as_ref())),
                self.email.is_some(),
            ),
            (
                Box::new(ConfigWrapper::new(self.feishu.as_ref())),
                self.feishu
                    .as_ref()
                    .is_some_and(|feishu| feishu.has_required_credentials())
                    || self
                        .feishu_instances
                        .iter()
                        .any(|instance| instance.config.has_required_credentials()),
            ),
            (
                Box::new(ConfigWrapper::new(self.dingtalk.as_ref())),
                self.dingtalk.is_some(),
            ),
            (
                Box::new(ConfigWrapper::new(self.wecom.as_ref())),
                self.wecom
                    .as_ref()
                    .is_some_and(|wecom| wecom.has_required_credentials())
                    || self.wecom_instances.iter().any(|instance| {
                        !WeComConfig::is_cron_instance(&instance.id)
                            && instance.config.has_required_credentials()
                    }),
            ),
            (
                Box::new(ConfigWrapper::new(self.wechat.as_ref())),
                self.wechat
                    .as_ref()
                    .is_some_and(|wechat| wechat.has_required_credentials())
                    || self.wechat_instances.iter().any(|instance| {
                        instance.config.has_required_credentials()
                    }),
            ),
            (
                Box::new(ConfigWrapper::new(self.qq.as_ref())),
                self.qq
                    .as_ref()
                    .is_some_and(|qq| qq.receive_mode == QQReceiveMode::Websocket)
                    || self.qq_instances.iter().any(|instance| {
                        instance.config.receive_mode == QQReceiveMode::Websocket
                        && !instance.config.app_id.trim().is_empty()
                        && !instance.config.app_secret.trim().is_empty()
                    })
            ),
        ];
        channels
    }

    fn channels(&self) -> Vec<(Box<dyn ConfigHandle>, bool)> {
        let mut ret = self.channels_except_webhook();
        ret.push((Box::new(ConfigWrapper::new(self.webhook.as_ref())), self.webhook.is_some()));
        ret
    }
}

pub(crate) struct ConfigWrapper<T: ChannelConfig>(std::marker::PhantomData<T>);

impl<T: ChannelConfig> ConfigWrapper<T> {
    pub(crate) fn new(_: Option<&T>) -> Self {
        Self(std::marker::PhantomData)
    }
}

impl<T: ChannelConfig> ConfigHandle for ConfigWrapper<T> {
    fn name(&self) -> &'static str {
        T::name()
    }

    fn desc(&self) -> &'static str {
        T::desc()
    }
}
