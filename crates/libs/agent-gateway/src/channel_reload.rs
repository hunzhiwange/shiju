use sha2::{Digest, Sha256};
fn hash_webhook_secret(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}
use super::channel_runtime::GatewayChannels;
use agent_config::runtime::{ChannelsConfig, Config};
use channel_qq::QQChannel;
use gateway_types::state::AppState;
use std::sync::Arc;
use std::time::Duration;

const CROSS_PROCESS_FALLBACK_INTERVAL: Duration = Duration::from_secs(30);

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
    let qq_webhook_enabled = config
        .qq
        .as_ref()
        .is_some_and(|qq| qq.receive_mode == agent_config::runtime_schema::QQReceiveMode::Webhook);

    GatewayChannels {
        webhook_disabled: config.unavailable_channels.contains("webhook:default"),
        runtimes: Default::default(),
        webhook_secret_hash,
        qq: qq_channel,
        qq_webhook_enabled,
    }
}

pub trait GatewayChannelSource {
    fn poll(
        &mut self,
        config: &Config,
    ) -> impl std::future::Future<Output = anyhow::Result<Option<ChannelsConfig>>> + Send;
}

fn apply_reloaded_channels<E, H>(
    state: &AppState<E, GatewayChannels, H>,
    config: &mut Config,
    channels: ChannelsConfig,
) {
    let mut snapshot = build_gateway_channels(&channels);
    let mut current = state.channels.lock();
    snapshot.runtimes = current.runtimes.clone();
    for runtime in snapshot.runtimes.lock().values() {
        runtime.project_state.lock().unwrap_or_else(|e| e.into_inner()).config = channels.clone();
    }
    *current = snapshot;
    drop(current);
    config.channels_config = channels;
    state.config.lock().channels_config = config.channels_config.clone();
    tracing::info!("Reloaded gateway channel configuration");
}

#[cfg(not(target_arch = "wasm32"))]
fn probe_sqlite_config_updated_at(config: &Config) -> Option<i64> {
    let home = config.config_path.parent()?;
    let database = agent_database::GlobalDatabase::for_home(home).ok()?;
    if database.provider() != agent_database::config::DatabaseProvider::Sqlite {
        return None;
    }
    let sqlite_path = database.sqlite_path().ok()?;
    if !sqlite_path.is_file() {
        return None;
    }
    database
        .with_sqlite_connection(|conn| {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'system_config_sections')",
                [],
                |row| row.get(0),
            )?;
            if !exists {
                return Ok(0_i64);
            }
            let updated_at_ms: i64 = conn.query_row(
                "SELECT COALESCE(MAX(updated_at_ms), 0) FROM system_config_sections",
                [],
                |row| row.get(0),
            )?;
            Ok(updated_at_ms)
        })
        .ok()
}

#[cfg(target_arch = "wasm32")]
fn probe_sqlite_config_updated_at(_config: &Config) -> Option<i64> {
    None
}

async fn poll_once<E, H, S: GatewayChannelSource>(
    state: &AppState<E, GatewayChannels, H>,
    config: &mut Config,
    source: &mut S,
) {
    match source.poll(config).await {
        Ok(Some(channels)) => apply_reloaded_channels(state, config, channels),
        Ok(None) => {}
        Err(_) => {
            tracing::warn!("Unable to reload gateway channels; keeping current configuration")
        }
    }
}

async fn watch_gateway_channels_loop<E, H, S: GatewayChannelSource>(
    state: AppState<E, GatewayChannels, H>,
    mut config: Config,
    mut source: S,
    mut config_changes: tokio::sync::watch::Receiver<u64>,
    fallback_period: Duration,
) -> anyhow::Result<()> {
    // Capture baseline stamp and run an initial sync once on startup.
    let mut last_db_stamp = {
        let probe_cfg = config.clone();
        tokio::task::spawn_blocking(move || probe_sqlite_config_updated_at(&probe_cfg))
            .await
            .ok()
            .flatten()
    };
    poll_once(&state, &mut config, &mut source).await;

    let mut fallback = tokio::time::interval(fallback_period);
    fallback.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    // Consume the initial immediate tick; subsequent ticks run every `fallback_period`.
    fallback.tick().await;

    loop {
        let should_poll = tokio::select! {
            changed = config_changes.changed() => {
                if changed.is_err() {
                    fallback.tick().await;
                }
                let probe_cfg = config.clone();
                if let Ok(stamp) = tokio::task::spawn_blocking(move || probe_sqlite_config_updated_at(&probe_cfg)).await {
                    last_db_stamp = stamp;
                }
                true
            }
            _ = fallback.tick() => {
                let probe_cfg = config.clone();
                let current_stamp = tokio::task::spawn_blocking(move || probe_sqlite_config_updated_at(&probe_cfg))
                    .await
                    .ok()
                    .flatten();
                match (last_db_stamp, current_stamp) {
                    (Some(prev), Some(curr)) if prev == curr => false,
                    (_, curr) => {
                        last_db_stamp = curr;
                        true
                    }
                }
            }
        };
        if should_poll {
            poll_once(&state, &mut config, &mut source).await;
        }
    }
}

pub async fn watch_gateway_channels_with_source<E, H, S: GatewayChannelSource>(
    state: AppState<E, GatewayChannels, H>,
    config: Config,
    source: S,
) -> anyhow::Result<()> {
    #[cfg(not(target_arch = "wasm32"))]
    let config_changes = agent_config::store::subscribe_config_changes();
    #[cfg(target_arch = "wasm32")]
    let (_tx, config_changes) = tokio::sync::watch::channel(0_u64);

    watch_gateway_channels_loop(
        state,
        config,
        source,
        config_changes,
        CROSS_PROCESS_FALLBACK_INTERVAL,
    )
    .await
}

#[cfg(test)]
#[path = "channel_reload_tests.rs"]
mod tests;
