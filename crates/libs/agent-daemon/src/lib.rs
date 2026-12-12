use agent_config::runtime::Config;
#[cfg(test)]
use agent_config::schema::ChannelsConfigExt;
use anyhow::Result;
use chrono::Utc;
use std::future::Future;
use std::io::ErrorKind;
use std::path::PathBuf;
use tokio::task::JoinHandle;
use tokio::time::Duration;
use tokio_util::sync::CancellationToken;


#[async_trait::async_trait]
pub trait DaemonHost: Send + Sync {
    async fn run_gateway(&self, host: &str, port: u16, config: Config, shutdown: CancellationToken) -> Result<()>;
    async fn start_channels(&self, config: Config) -> Result<()>;
    async fn run_scheduler(&self, config: Config) -> Result<()>;
}

const STATUS_FLUSH_SECONDS: u64 = 5;

const GATEWAY_PROBE_TIMEOUT_MILLIS: u64 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShutdownSignal {
    CtrlC,
    SigTerm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExistingGatewayStatus {
    Missing,
    Compatible,
    Stale,
}

fn shutdown_reason(signal: ShutdownSignal) -> &'static str {
    match signal {
        ShutdownSignal::CtrlC => "shutdown requested (SIGINT)",
        ShutdownSignal::SigTerm => "shutdown requested (SIGTERM)",
    }
}

#[cfg(unix)]
fn shutdown_hint() -> &'static str {
    "Ctrl+C or SIGTERM to stop"
}

#[cfg(not(unix))]
fn shutdown_hint() -> &'static str {
    "Ctrl+C to stop"
}

pub async fn wait_for_shutdown_signal() -> Result<ShutdownSignal> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};

        let mut sigterm = signal(SignalKind::terminate())?;
        tokio::select! {
            ctrl_c = tokio::signal::ctrl_c() => {
                ctrl_c?;
                Ok(ShutdownSignal::CtrlC)
            }
            sigterm_result = sigterm.recv() => match sigterm_result {
                Some(()) => Ok(ShutdownSignal::SigTerm),
                None => anyhow::bail!("SIGTERM signal stream unexpectedly closed"),
            },
        }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await?;
        Ok(ShutdownSignal::CtrlC)
    }
}

pub async fn run(config: Config, host: String, port: u16, services: std::sync::Arc<dyn DaemonHost>) -> Result<()> {
    let initial_backoff = config.reliability.channel_initial_backoff_secs.max(1);
    let max_backoff = config.reliability.channel_max_backoff_secs.max(initial_backoff);

    agent_health::mark_component_ok("daemon");

    let mut handles: Vec<JoinHandle<()>> = vec![spawn_state_writer(config.clone())];
    let existing_gateway_status = existing_gateway_status(&host, port).await;
    let gateway_already_running = existing_gateway_status != ExistingGatewayStatus::Missing;

    let gateway_shutdown = CancellationToken::new();
    let gateway_supervisor = if existing_gateway_status == ExistingGatewayStatus::Compatible {
        agent_health::mark_component_ok("gateway");
        tracing::info!(
            host = %host,
            port,
            "Gateway already running on requested address; daemon will not bind a duplicate gateway"
        );
        None
    } else if existing_gateway_status == ExistingGatewayStatus::Stale {
        agent_health::mark_component_error(
            "gateway",
            "existing gateway is missing cron history API",
        );
        tracing::error!(
            host = %host,
            port,
            "Existing gateway is healthy but missing cron history API; stop the old gateway process and restart daemon to load the updated gateway"
        );
        None
    } else {
        let gateway_cfg = config.clone();
        let gateway_services = services.clone();
        let gateway_host = host.clone();
        let shutdown = gateway_shutdown.clone();
        Some(tokio::spawn(supervise_component(
            "gateway".into(),
            initial_backoff,
            max_backoff,
            gateway_shutdown.clone(),
            move || {
                let cfg = gateway_cfg.clone();
                let services = gateway_services.clone();
                let host = gateway_host.clone();
                let shutdown = shutdown.clone();
                async move {
                    services.run_gateway(&host, port, cfg, shutdown)
                    .await
                }
            },
        )))
    };

    let channels_cfg = config.clone();
    let channel_services = services.clone();
    handles.push(tokio::spawn(async move {
        if let Err(_error) = channel_services.start_channels(channels_cfg).await {
            agent_health::mark_component_error("channels", "channel runtime stopped");
            tracing::warn!("Channel configuration watcher stopped");
        }
    }));

    if config.cron.enabled {
        let scheduler_cfg = config.clone();
        let scheduler_services = services.clone();
        handles.push(spawn_component_supervisor(
            "scheduler",
            initial_backoff,
            max_backoff,
            move || {
                let cfg = scheduler_cfg.clone();
                let services = scheduler_services.clone();
                async move { services.run_scheduler(cfg).await }
            },
        ));
    } else {
        agent_health::mark_component_ok("scheduler");
        tracing::info!("Cron disabled; scheduler supervisor not started");
    }

    println!("💡 VibeWindow daemon started");
    if gateway_already_running {
        println!("   Gateway:  http://{host}:{port} (already running)");
    } else {
        println!("   Gateway:  http://{host}:{port}");
    }
    println!("   Components: gateway, channels, scheduler");
    println!("   {}", shutdown_hint());

    let signal = wait_for_shutdown_signal().await;
    if let Ok(signal) = signal.as_ref() {
        agent_health::mark_component_error("daemon", shutdown_reason(*signal));
    }

    gateway_shutdown.cancel();
    let stopped = shutdown_handles(handles).await;
    if stopped > 0 {
        tracing::info!(stopped, "Stopped daemon background tasks");
    }

    if let Some(gateway) = gateway_supervisor {
        gateway.await??;
    }

    signal.map(|_| ())
}

async fn existing_gateway_status(host: &str, port: u16) -> ExistingGatewayStatus {
    let health_url = gateway_health_url(host, port);
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_millis(GATEWAY_PROBE_TIMEOUT_MILLIS))
        .build()
    else {
        return ExistingGatewayStatus::Missing;
    };
    let Ok(response) = client.get(health_url).send().await else {
        return ExistingGatewayStatus::Missing;
    };
    if !response.status().is_success() {
        return ExistingGatewayStatus::Missing;
    }
    let Ok(body) = response.json::<serde_json::Value>().await else {
        return ExistingGatewayStatus::Missing;
    };
    let is_vibewindow = body.get("status").and_then(serde_json::Value::as_str) == Some("ok")
        && body.get("runtime").is_some();
    if !is_vibewindow {
        return ExistingGatewayStatus::Missing;
    }

    let history_url = gateway_cron_history_probe_url(host, port);
    let Ok(response) = client.get(history_url).send().await else {
        return ExistingGatewayStatus::Stale;
    };
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        ExistingGatewayStatus::Stale
    } else {
        ExistingGatewayStatus::Compatible
    }
}

fn gateway_health_url(host: &str, port: u16) -> String {
    format!("{}/v1/health", gateway_base_url(host, port))
}

fn gateway_cron_history_probe_url(host: &str, port: u16) -> String {
    format!("{}/v1/cron/runs/__probe__", gateway_base_url(host, port))
}

fn gateway_base_url(host: &str, port: u16) -> String {
    let probe_host = match host.trim() {
        "" => "127.0.0.1",
        "0.0.0.0" => "127.0.0.1",
        "::" => "::1",
        other => other,
    };

    let host_part = if probe_host.contains(':') && !probe_host.starts_with('[') {
        format!("[{probe_host}]")
    } else {
        probe_host.to_string()
    };
    format!("http://{host_part}:{port}")
}

async fn shutdown_handles(handles: Vec<JoinHandle<()>>) -> usize {
    let mut stopped = 0usize;
    for handle in &handles {
        if !handle.is_finished() {
            handle.abort();
            stopped += 1;
        }
    }

    for handle in handles {
        let _ = handle.await;
    }
    stopped
}

pub fn state_file_path(config: &Config) -> PathBuf {
    config
        .config_path
        .parent()
        .map_or_else(|| PathBuf::from("."), PathBuf::from)
        .join("daemon_state.json")
}

fn spawn_state_writer(config: Config) -> JoinHandle<()> {
    tokio::spawn(async move {
        let path = state_file_path(&config);

        if let Some(parent) = path.parent() {
            let _ = tokio::fs::create_dir_all(parent).await;
        }

        let mut interval = tokio::time::interval(Duration::from_secs(STATUS_FLUSH_SECONDS));
        loop {
            interval.tick().await;

            let mut json = agent_health::snapshot_json();
            if let Some(obj) = json.as_object_mut() {
                obj.insert("written_at".into(), serde_json::json!(Utc::now().to_rfc3339()));
            }

            let data = serde_json::to_vec_pretty(&json).unwrap_or_else(|_| b"{}".to_vec());
            let _ = tokio::fs::write(&path, data).await;
        }
    })
}

fn spawn_component_supervisor<F, Fut>(
    name: impl Into<String>,
    initial_backoff_secs: u64,
    max_backoff_secs: u64,
    run_component: F,
) -> JoinHandle<()>
where
    F: FnMut() -> Fut + Send + 'static,
    Fut: Future<Output = Result<()>> + Send + 'static,
{
    let name = name.into();
    tokio::spawn(async move {
        let _ = supervise_component(
            name,
            initial_backoff_secs,
            max_backoff_secs,
            CancellationToken::new(),
            run_component,
        )
        .await;
    })
}

async fn supervise_component<F, Fut>(
    name: String,
    initial_backoff_secs: u64,
    max_backoff_secs: u64,
    shutdown: CancellationToken,
    mut run_component: F,
) -> Result<()>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<()>>,
{
    let mut backoff = initial_backoff_secs.max(1);
    let max_backoff = max_backoff_secs.max(backoff);

    while !shutdown.is_cancelled() {
        agent_health::mark_component_ok(&name);
        match run_component().await {
            result if shutdown.is_cancelled() => return result,
            Ok(()) => {
                agent_health::mark_component_error(
                    &name,
                    "component exited unexpectedly",
                );
                tracing::warn!("Daemon component '{name}' exited unexpectedly");
                backoff = initial_backoff_secs.max(1);
            }
            Err(e) => {
                agent_health::mark_component_error(&name, e.to_string());
                if is_non_retryable_component_error(&name, &e) {
                    tracing::error!(
                        "Daemon component '{name}' failed with a non-retryable error: {e}"
                    );
                    break;
                }
                tracing::error!("Daemon component '{name}' failed: {e}");
            }
        }

        agent_health::bump_component_restart(&name);
        tokio::select! {
            biased;
            () = shutdown.cancelled() => break,
            () = tokio::time::sleep(Duration::from_secs(backoff)) => {}
        }
        backoff = backoff.saturating_mul(2).min(max_backoff);
    }
    Ok(())
}

fn is_non_retryable_component_error(name: &str, error: &anyhow::Error) -> bool {
    name == "gateway"
        && error.chain().any(|cause| {
            cause
                .downcast_ref::<std::io::Error>()
                .is_some_and(|io_error| io_error.kind() == ErrorKind::AddrInUse)
        })
}

#[cfg(test)]
fn has_supervised_channels(config: &Config) -> bool {
    config.channels_config.channels_except_webhook().iter().any(|(_, ok)| *ok)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
