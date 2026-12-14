use agent_config::runtime::Config;
use anyhow::Result;
#[cfg(not(target_arch = "wasm32"))]
use channel_types::{Channel, SendMessage};
#[cfg(not(target_arch = "wasm32"))]
use channel_email_channel::EmailChannel;
#[cfg(not(target_arch = "wasm32"))]
use channel_qq::QQChannel;
#[cfg(not(target_arch = "wasm32"))]
pub async fn deliver_announcement(
    host: &dyn crate::delivery::DeliveryHost,
    config: &Config,
    channel: &str,
    target: &str,
    output: &str,
) -> Result<()> {
    let channel = channel.to_ascii_lowercase();
    if super::delivery::is_wecom(&channel) {
        return super::delivery::send(host, config, &channel, target, output).await;
    }
    if config.channels_config.unavailable_channels.contains(&format!("{channel}:default")) {
        anyhow::bail!(
            "channel credentials unavailable; repair channel configuration before delivery"
        );
    }
    match channel.as_str() {
        "qq" => {
            let qq = config
                .channels_config
                .qq
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("qq channel not configured"))?;
            let channel =
                QQChannel::new(qq.app_id.clone(), qq.app_secret.clone(), qq.allowed_users.clone());
            channel.send(&SendMessage::new(output, target)).await?;
        }
        "email" => {
            let email = config
                .channels_config
                .email
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("email channel not configured"))?;
            let channel = EmailChannel::new(email.clone());
            channel.send(&SendMessage::new(output, target)).await?;
        }
        other => anyhow::bail!("unsupported delivery channel: {other}"),
    }

    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub async fn deliver_announcement(
    _host: &dyn crate::delivery::DeliveryHost,
    _config: &Config,
    _channel: &str,
    _target: &str,
    _output: &str,
) -> Result<()> {
    if super::delivery::is_wecom(_channel) {
        anyhow::bail!("企微投递不支持 WASM，请使用原生 daemon");
    }
    Ok(())
}
