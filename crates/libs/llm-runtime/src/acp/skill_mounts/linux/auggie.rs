//! Auggie consumes the host-owned strict projection in its private model file.
#[cfg(target_os = "linux")]
use super::LinuxMcpLaunch;
use super::LinuxMounts;

pub(super) fn mounts() -> LinuxMounts {
    #[cfg(not(target_os = "linux"))]
    return LinuxMounts::default();
    #[cfg(target_os = "linux")]
    {
        if !acp_agent_registry::reviewed_agent_command("auggie").is_ok_and(|entry| entry.is_some())
        {
            return LinuxMounts::default();
        }
        LinuxMounts {
            skills: Some(super::auggie::publish_linux),
            mcp: Some(LinuxMcpLaunch::AuggieGateway),
        }
    }
}
