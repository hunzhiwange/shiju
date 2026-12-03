//! Auggie's GNU/Linux model driver slot.
use super::LinuxDriver;

pub(super) fn driver() -> Option<LinuxDriver> {
    #[cfg(not(target_os = "linux"))]
    return None;
    #[cfg(target_os = "linux")]
    Some(LinuxDriver {
        protocol: model_protocols::ModelProtocol::Chat,
        verify_host: |config| {
            anyhow::ensure!(config.args == ["--acp"], "Auggie requires fixed ACP arguments");
            acp_agent_registry::verify_reviewed_linux_host_entry(
                "auggie",
                &config.command,
                &config.args,
            )
            .map_err(anyhow::Error::msg)
        },
        configure: super::auggie::configure_linux,
    })
}

/// Availability only, for a config constructed from this invocation's reviewed
/// registry discovery. This never authorizes a launch or accepts request input.
pub(super) fn verify_discovered_entry(
    config: &agent_config::schema::AcpAgentConfig,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        config.args == ["--acp"] && config.env.is_empty(),
        "Auggie discovery requires fixed ACP arguments without launch environment"
    );
    let command = std::path::Path::new(&config.command);
    anyhow::ensure!(command.is_absolute(), "Auggie discovery requires an absolute entry");
    let canonical = command.canonicalize()?;
    anyhow::ensure!(
        canonical == command && canonical.is_file(),
        "Auggie discovered entry must be the canonical launcher file"
    );
    Ok(())
}
