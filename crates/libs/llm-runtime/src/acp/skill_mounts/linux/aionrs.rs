//! AionRS mounts share the installed source-built runtime and current host review.
use super::{LinuxMcpLaunch, LinuxMounts};

pub(super) fn mounts() -> LinuxMounts {
    if !acp_agent_registry::reviewed_agent_command("aionrs").is_ok_and(|entry| entry.is_some()) {
        return LinuxMounts::default();
    }
    LinuxMounts {
        skills: Some(super::aionrs::publish_linux),
        mcp: Some(LinuxMcpLaunch::AionrsBroker),
    }
}
