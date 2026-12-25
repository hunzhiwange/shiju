use super::DeliveryConfig;
use crate::config::Config;
use anyhow::{Result, bail};

pub(crate) fn validate(config: &Config, delivery: &DeliveryConfig) -> Result<()> {
    agent_cron::delivery::validate(&super::scheduler::Host, config, delivery)
}
pub(crate) async fn validate_saved(config: &Config, delivery: &DeliveryConfig) -> Result<()> {
    agent_cron::delivery::validate_saved(&super::scheduler::Host, config, delivery).await
}
pub(crate) async fn apply_result(
    config: &Config,
    job: &super::CronJob,
    success: bool,
    output: &str,
) -> (bool, String) {
    agent_cron::delivery::apply_result(&super::scheduler::Host, config, job, success, output).await
}
#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn latest_config(config: &Config) -> Result<Config> {
    let mut watcher = crate::config::schema::ChannelConfigWatcher::new(config, true)
        .await
        .map_err(|_| anyhow::anyhow!("企微配置读取失败，请检查配置存储后重试"))?;
    let mut latest = config.clone();
    latest.channels_config = watcher
        .load_for_delivery(config)
        .await
        .map_err(|_| anyhow::anyhow!("企微配置读取失败，请检查配置存储后重试"))?;
    Ok(latest)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn cron_wecom_scope(
    config: &Config,
    id: &str,
) -> Result<crate::channels::wecom::runtime::WeComRuntimeScope> {
    anyhow::ensure!(
        config_channel_services::WeComConfig::is_cron_instance(id),
        "企微通知实例选择无效"
    );
    Ok(crate::channels::wecom::runtime::WeComRuntimeScope::from_config(
        config,
        crate::session::ui_store::current_tenant_scope(),
    )?
    .with_instance_id(id))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn cron_wecom_bot<'a>(
    config: &'a Config,
    id: &str,
) -> Result<&'a config_channel_services::WeComConfig> {
    anyhow::ensure!(
        config_channel_services::WeComConfig::is_cron_instance(id),
        "企微通知实例选择无效"
    );
    let channels = &config.channels_config;
    let bot = channels
        .wecom_instances
        .iter()
        .find(|instance| instance.id == id)
        .map(|instance| &instance.config)
        .filter(|bot| bot.has_required_credentials())
        .ok_or_else(|| anyhow::anyhow!("企微定时任务机器人未配置，请前往通道连接"))?;
    anyhow::ensure!(
        !channels.unavailable_channels.contains(&format!("wecom:{id}")),
        "企微定时任务机器人凭据不可用，请重新连接"
    );
    Ok(bot)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
tokio::task_local! {
    pub(crate) static TEST_WEBHOOK_ENDPOINT: reqwest::Url;
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn send_validated(
    config: &Config,
    channel: &str,
    target: &str,
    output: &str,
) -> Result<()> {
    match channel.to_ascii_lowercase().as_str() {
        "wecom_cron" => {
            let id = target;
            let scope = cron_wecom_scope(config, id)?;
            let bot = cron_wecom_bot(config, id)?;
            let recipient =
                crate::channels::wecom::runtime::cron_recipient(&scope, &bot.bot_id, &bot.secret)?
                    .ok_or_else(|| {
                        anyhow::anyhow!("企微定时任务机器人尚未绑定接收会话，请前往通道绑定")
                    })?;
            let handle = crate::channels::wecom::runtime::connected_with_credentials(
                &scope,
                &bot.bot_id,
                &bot.secret,
            )?;
            handle.send_proactive(&recipient, output).await
        }
        "wecom" => {
            let scope = crate::channels::wecom::runtime::WeComRuntimeScope::from_config(
                config,
                crate::session::ui_store::current_tenant_scope(),
            )?;
            let credentials = config.channels_config.wecom.as_ref().expect("validated credentials");
            let handle = crate::channels::wecom::runtime::connected_with_credentials(
                &scope,
                &credentials.bot_id,
                &credentials.secret,
            )?;
            handle.send_proactive(target.trim(), output).await
        }
        "wecom_webhook" => {
            let sender = crate::channels::wecom::webhook::WeComWebhook::new(target)?;
            #[cfg(test)]
            let sender = TEST_WEBHOOK_ENDPOINT
                .try_with(|endpoint| {
                    crate::channels::wecom::webhook::WeComWebhook::new_for_test(
                        endpoint.clone(),
                        std::time::Duration::from_secs(2),
                    )
                })
                .unwrap_or(sender);
            sender.send(output).await
        }
        _ => bail!("unsupported WeCom delivery channel"),
    }
}
