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
                anyhow::ensure!(
                    config.args.is_empty()
                        && config.env.keys().all(|key| key == super::super::profile::REFERENCE_ENV),
                    "aionrs requires its fixed Linux model launch configuration"
                );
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
