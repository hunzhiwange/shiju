use super::*;

pub fn classify_health_result(
    result: &std::result::Result<bool, tokio::time::error::Elapsed>,
) -> ChannelHealthState {
    match result {
        Ok(true) => ChannelHealthState::Healthy,
        Ok(false) => ChannelHealthState::Unhealthy,
        Err(_) => ChannelHealthState::Timeout,
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ChannelDoctorSummary {
    pub healthy: u32,
    pub unhealthy: u32,
    pub timeout: u32,
}

pub async fn doctor_channels(config: Config, tenant: vw_api_transport::id::TenantScope) -> Result<()> {
    let channels = collect_configured_channels(&config, tenant, "health check");
    run_channel_health_checks(
        channels,
        config.channels_config.webhook.is_some(),
        Duration::from_secs(10),
    )
    .await?;
    Ok(())
}

pub async fn run_channel_health_checks(
    channels: Vec<ConfiguredChannel>,
    has_webhook: bool,
    health_timeout: Duration,
) -> Result<ChannelDoctorSummary> {
    if channels.is_empty() {
        println!("No real-time channels configured.");
        return Ok(ChannelDoctorSummary::default());
    }

    println!("🩺 VibeWindow Channel Doctor");
    println!();

    let mut summary = ChannelDoctorSummary::default();

    for configured in channels {
        let result = tokio::time::timeout(health_timeout, configured.channel.health_check()).await;
        let state = classify_health_result(&result);

        match state {
            ChannelHealthState::Healthy => {
                summary.healthy += 1;
                println!("  ✅ {:<9} healthy", configured.display_name);
            }
            ChannelHealthState::Unhealthy => {
                summary.unhealthy += 1;
                println!("  ❌ {:<9} unhealthy (auth/config/network)", configured.display_name);
            }
            ChannelHealthState::Timeout => {
                summary.timeout += 1;
                println!("  ⏱️  {:<9} timed out (>10s)", configured.display_name);
            }
        }
    }

    if has_webhook {
        println!("  ℹ️  Webhook   check via `shiju gateway` then GET /health");
    }

    println!();
    println!(
        "Summary: {} healthy, {} unhealthy, {} timed out",
        summary.healthy, summary.unhealthy, summary.timeout
    );
    Ok(summary)
}
