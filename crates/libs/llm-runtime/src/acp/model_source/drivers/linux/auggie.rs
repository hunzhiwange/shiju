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
