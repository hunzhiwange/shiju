//! AionRS GNU/Linux reviewed Chat binding. Mounts remain independently gated.
use super::LinuxDriver;

pub(super) fn driver() -> Option<LinuxDriver> {
    #[cfg(not(target_os = "linux"))]
    return None;
    #[cfg(target_os = "linux")]
    {
        if !super::super::LINUX_GNU {
            return None;
        }
        Some(LinuxDriver {
            protocol: model_protocols::ModelProtocol::Chat,
            verify_host: |config| {
                verify_configuration(config)?;
                acp_agent_registry::verify_reviewed_linux_host_entry(
                    "aionrs",
                    &config.command,
                    &config.args,
                )
                .map_err(anyhow::Error::msg)
            },
            configure: super::aionrs::configure,
        })
    }
}

fn verify_configuration(config: &agent_config::schema::AcpAgentConfig) -> anyhow::Result<()> {
    anyhow::ensure!(
        config.args.is_empty()
            && config.env.keys().all(|key| key == super::super::profile::REFERENCE_ENV),
        "aionrs requires its fixed Linux model launch configuration"
    );
    Ok(())
}

/// Availability only: the caller constructs this config from this invocation's
/// reviewed registry discovery, with no user-supplied command or environment.
/// This does not authorize a launch or replace its active-lease verification.
pub(super) fn verify_discovered_entry(
    config: &agent_config::schema::AcpAgentConfig,
) -> anyhow::Result<()> {
    verify_configuration(config)?;
    anyhow::ensure!(config.env.is_empty(), "AionRS discovery must not inherit launch environment");
    let command = std::path::Path::new(&config.command);
    anyhow::ensure!(command.is_absolute(), "AionRS discovery requires an absolute entry");
    anyhow::ensure!(command.canonicalize()?.is_file(), "AionRS discovered entry is missing");
    Ok(())
}
