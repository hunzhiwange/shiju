use super::*;

pub fn spawn_supervised_listener(
    ch: ConfiguredChannel,
    tx: tokio::sync::mpsc::Sender<traits::ChannelMessage>,
) -> tokio::task::JoinHandle<()> {
    spawn_supervised_listener_with_health_interval(
        ch,
        tx,
        Duration::from_secs(CHANNEL_HEALTH_HEARTBEAT_SECS),
    )
}

pub fn spawn_supervised_listener_with_health_interval(
    ch: ConfiguredChannel,
    tx: tokio::sync::mpsc::Sender<traits::ChannelMessage>,
    health_interval: Duration,
) -> tokio::task::JoinHandle<()> {
    let health_interval =
        if health_interval.is_zero() { Duration::from_secs(1) } else { health_interval };

    agent_util::spawn(async move {
        let component = format!("channel:{}", ch.channel.name());
        const INITIAL_BACKOFF: Duration = Duration::from_secs(2);
        const MAX_BACKOFF: Duration = Duration::from_secs(60);
        let mut backoff = INITIAL_BACKOFF;

        loop {
            agent_health::mark_component_ok(&component);
            let mut health = tokio::time::interval(health_interval);
            health.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let result = {
                let listen_future = ch.listen(tx.clone());
                tokio::pin!(listen_future);

                loop {
                    tokio::select! {
                        _ = health.tick() => {
                            agent_health::mark_component_ok(&component);
                        }
                        result = &mut listen_future => break result,
                    }
                }
            };

            if tx.is_closed() {
                break;
            }

            match result {
                Ok(()) => {
                    tracing::warn!("Channel {} exited unexpectedly; restarting", ch.channel.name());
                    agent_health::mark_component_error(
                        &component,
                        "listener exited unexpectedly",
                    );
                    backoff = INITIAL_BACKOFF;
                }
                Err(e) => {
                    tracing::error!("Channel {} error: {e}; restarting", ch.channel.name());
                    agent_health::mark_component_error(&component, e.to_string());
                }
            }

            agent_health::bump_component_restart(&component);
            tokio::time::sleep(backoff).await;
            backoff = backoff.saturating_mul(2).min(MAX_BACKOFF);
        }
    })
}

#[cfg(test)]
#[path = "listener_tests.rs"]
mod listener_tests;
