//! 网关通道快照构造与数据库配置重载。

use sha2::{Digest, Sha256};
fn hash_webhook_secret(value: &str) -> String { hex::encode(Sha256::digest(value.as_bytes())) }
use gateway_types::state::AppState;
use super::channel_runtime::GatewayChannels;
use channel_qq::QQChannel;
use agent_config::runtime::{ChannelsConfig, Config};
use std::sync::Arc;

pub fn build_gateway_channels(config: &ChannelsConfig) -> GatewayChannels {
    let config = config.available_channels();
    let webhook_secret_hash: Option<Arc<str>> = config.webhook.as_ref().and_then(|webhook| {
        webhook.secret.as_ref().and_then(|raw_secret| {
            let trimmed_secret = raw_secret.trim();
            (!trimmed_secret.is_empty())
                .then(|| Arc::<str>::from(hash_webhook_secret(trimmed_secret)))
        })
    });

    let qq_channel: Option<Arc<QQChannel>> = config.qq.as_ref().map(|qq_cfg| {
        Arc::new(QQChannel::new(
            qq_cfg.app_id.clone(),
            qq_cfg.app_secret.clone(),
            qq_cfg.allowed_users.clone(),
        ))
    });
    let qq_webhook_enabled = config.qq.as_ref().is_some_and(|qq| {
        qq.receive_mode == agent_config::runtime_schema::QQReceiveMode::Webhook
    });

    GatewayChannels {
        webhook_disabled: config.unavailable_channels.contains("webhook:default"),
        runtimes: Default::default(),
        webhook_secret_hash,
        qq: qq_channel,
        qq_webhook_enabled,
    }
}

/// Persisted channel source; the host owns database initialization and tenant capture.
pub trait GatewayChannelSource {
    fn poll(&mut self, config: &Config) -> impl std::future::Future<Output = anyhow::Result<Option<ChannelsConfig>>> + Send;
}

pub async fn watch_gateway_channels_with_source<E, H, S: GatewayChannelSource>(
    state: AppState<E, GatewayChannels, H>,
    mut config: Config,
    mut source: S,
) -> anyhow::Result<()> {
    let mut interval = tokio::time::interval(std::time::Duration::from_secs(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        match source.poll(&config).await {
            Ok(Some(channels)) => {
                let mut snapshot = build_gateway_channels(&channels);
                let mut current = state.channels.lock();
                snapshot.runtimes = current.runtimes.clone();
                for runtime in snapshot.runtimes.lock().values() {
                    runtime.project_state.lock().unwrap_or_else(|e| e.into_inner()).config =
                        channels.clone();
                }
                *current = snapshot;
                drop(current);
                config.channels_config = channels;
                state.config.lock().channels_config = config.channels_config.clone();
                tracing::info!("Reloaded gateway channel configuration");
            }
            Ok(None) => {}
            Err(_) => {
                tracing::warn!("Unable to reload gateway channels; keeping current configuration")
            }
        }
    }
}

#[cfg(test)]
#[path = "channel_reload_tests.rs"]
mod tests;
