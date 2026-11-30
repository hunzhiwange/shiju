//! 从配置构造已启用的消息通道。

use super::*;
#[cfg(not(target_arch = "wasm32"))]
use agent_config::runtime_schema::WeComConfig;
#[cfg(not(target_arch = "wasm32"))]
use channel_wechat::WeChatChannel;
#[cfg(not(target_arch = "wasm32"))]
use channel_wecom::WeComChannel;

fn instance_display_name(channel_name: &str, instance_id: &str) -> String {
    format!("{channel_name}({instance_id})")
}

#[cfg(not(target_arch = "wasm32"))]
fn channel_instance_display_name(channel_name: &str, instance_id: &str) -> String {
    if instance_id == "default" {
        channel_name.to_owned()
    } else {
        instance_display_name(channel_name, instance_id)
    }
}

/// The notification robot listens for pairing without starting the Agent dispatcher.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn configured_cron_wecom(
    config: &Config,
    tenant: vw_api_transport::id::TenantScope,
) -> Vec<ConfiguredChannel> {
    let settings = &config.channels_config;
    let Ok(scope) = channel_wecom::runtime::WeComRuntimeScope::from_config(config, tenant) else {
        return Vec::new();
    };
    settings.wecom_instances.iter().filter_map(|instance| {
        let id = instance.id.as_str();
        let bot = &instance.config;
        if !WeComConfig::is_cron_instance(id) || !bot.has_required_credentials()
            || settings.unavailable_channels.contains(&format!("wecom:{id}"))
        {
            return None;
        }
        if settings.wecom.iter().any(|chat| chat.bot_id == bot.bot_id)
            || settings.wecom_instances.iter().any(|other| {
                other.id != id && other.config.bot_id == bot.bot_id
            })
        {
            tracing::warn!("Skipping a scheduled-task WeCom instance with a duplicate robot");
            return None;
        }
        Some(ConfiguredChannel::new(
            channel_instance_display_name("WeCom task notifications", id),
            Arc::new(WeComChannel::new(bot.bot_id.clone(), bot.secret.clone())
                .with_runtime_scope(scope.clone().with_instance_id(id))),
        ).with_instance_id(id))
    }).collect()
}

/// 构造凭据可用的监听通道；QQ Webhook 由网关处理。
pub fn collect_configured_channels(
    config: &Config,
    tenant: vw_api_transport::id::TenantScope,
    _skip_context: &str,
) -> Vec<ConfiguredChannel> {
    let mut channels = Vec::new();
    if let Err(err) = config
        .channels_config
        .validate_instance_default_projects()
        .and_then(|()| config.channels_config.validate_instance_execution())
    {
        tracing::warn!("Channel default project config is invalid: {err}; skipping channels.");
        return channels;
    }
    let mut available_config = config.clone();
    available_config.channels_config = config.channels_config.available_channels();
    let config = &available_config;
    let channel_instance_profiles_valid = match config
        .channels_config
        .resolve_channel_instance_profiles()
    {
        Ok(_) => true,
        Err(err) => {
            tracing::warn!(
                "Channel instance profile config is invalid: {err}; skipping channels with named instance support."
            );
            false
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    if let Some(ref email_cfg) = config.channels_config.email {
        channels.push(ConfiguredChannel::new(
            "Email",
            Arc::new(channel_email_channel::EmailChannel::new(email_cfg.clone())),
        ));
    }

    #[cfg(feature = "channel-lark")]
    if channel_instance_profiles_valid {
        if let Some(ref fs) = config.channels_config.feishu
            && fs.has_required_credentials() {
                channels.push(ConfiguredChannel::new(
                    "Feishu",
                    Arc::new(LarkChannel::from_feishu_config(fs)),
                ));
            }

        for feishu_instance in &config.channels_config.feishu_instances {
            if feishu_instance.config.has_required_credentials() {
                channels.push(
                    ConfiguredChannel::new(
                        instance_display_name("Feishu", &feishu_instance.id),
                        Arc::new(LarkChannel::from_feishu_config(&feishu_instance.config)),
                    )
                    .with_instance_id(&feishu_instance.id),
                );
            }
        }
    }

    // 当未启用 channel-lark 特性但配置了 Feishu 时，记录警告
    #[cfg(not(feature = "channel-lark"))]
    if config.channels_config.feishu.is_some()
        || !config.channels_config.feishu_instances.is_empty()
    {
        let feishu_instance_count = usize::from(config.channels_config.feishu.is_some())
            + config.channels_config.feishu_instances.len();
        tracing::warn!(
            "Feishu channel has {feishu_instance_count} configured instance(s) but this build was compiled without `channel-lark`; skipping Feishu health check."
        );
    }

    // ==================== DingTalk 通道配置 ====================
    // DingTalk 是阿里巴巴的企业协作平台
    #[cfg(not(target_arch = "wasm32"))]
    if channel_instance_profiles_valid {
        if let Some(ref dt) = config.channels_config.dingtalk {
            channels.push(ConfiguredChannel::new(
                "DingTalk",
                Arc::new(DingTalkChannel::new(
                    dt.client_id.clone(),     // 钉钉应用 Client ID
                    dt.client_secret.clone(), // 钉钉应用 Client Secret
                    dt.allowed_users.clone(), // 允许的用户列表
                )),
            ));
        }

        for dingtalk_instance in &config.channels_config.dingtalk_instances {
            let dt = &dingtalk_instance.config;
            channels.push(
                ConfiguredChannel::new(
                    instance_display_name("DingTalk", &dingtalk_instance.id),
                    Arc::new(DingTalkChannel::new(
                        dt.client_id.clone(),
                        dt.client_secret.clone(),
                        dt.allowed_users.clone(),
                    )),
                )
                .with_instance_id(&dingtalk_instance.id),
            );
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    if channel_instance_profiles_valid {
        let settings = &config.channels_config;
        let qq_instances = settings.qq.iter().map(|cfg| ("default", cfg)).chain(
            settings.qq_instances.iter().map(|instance| (instance.id.as_str(), &instance.config)),
        );
        for (id, qq) in qq_instances {
            if qq.receive_mode == agent_config::runtime_schema::QQReceiveMode::Webhook {
                if id != "default" {
                    tracing::warn!("Named QQ instances require WebSocket; skipping listener");
                }
                continue;
            }
            if qq.app_id.trim().is_empty() || qq.app_secret.trim().is_empty() {
                continue;
            }
            channels.push(
                ConfiguredChannel::new(
                    channel_instance_display_name("QQ", id),
                    Arc::new(QQChannel::new(
                        qq.app_id.clone(),
                        qq.app_secret.clone(),
                        qq.allowed_users.clone(),
                    )),
                )
                .with_instance_id(id),
            );
        }

        let wecom_instances = settings.wecom.iter().map(|cfg| ("default", cfg)).chain(
            settings
                .wecom_instances
                .iter()
                .map(|instance| (instance.id.as_str(), &instance.config)),
        );
        for (id, wecom) in wecom_instances {
            if WeComConfig::is_cron_instance(id) || !wecom.has_required_credentials() {
                continue;
            }
            match channel_wecom::runtime::WeComRuntimeScope::from_config(config, tenant.clone()) {
                Ok(scope) => channels.push(
                    ConfiguredChannel::new(
                        channel_instance_display_name("WeCom", id),
                        Arc::new(
                            WeComChannel::new(wecom.bot_id.clone(), wecom.secret.clone())
                                .with_runtime_scope(scope.with_instance_id(id)),
                        ),
                    )
                    .with_instance_id(id),
                ),
                Err(_) => tracing::warn!(
                    "Cannot resolve WeCom configuration storage scope; skipping channel"
                ),
            }
        }

        let wechat_instances = settings.wechat.iter().map(|cfg| ("default", cfg)).chain(
            settings
                .wechat_instances
                .iter()
                .map(|instance| (instance.id.as_str(), &instance.config)),
        );
        for (id, wechat) in wechat_instances {
            if !wechat.has_required_credentials() {
                continue;
            }
            match WeChatChannel::new(wechat.bot_token.clone(), wechat.base_url.clone()) {
                Ok(channel) => channels.push(
                    ConfiguredChannel::new(
                        channel_instance_display_name("WeChat", id),
                        Arc::new(channel),
                    )
                    .with_instance_id(id),
                ),
                Err(error) => tracing::warn!("WeChat channel configuration rejected: {error}"),
            }
        }
    }


    // 返回所有已配置的通道列表
    channels
}
