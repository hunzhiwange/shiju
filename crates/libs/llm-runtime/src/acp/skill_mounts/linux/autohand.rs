//! AutoHand's GNU/Linux session mount slot.
use super::LinuxMounts;

pub(super) fn mounts() -> LinuxMounts {
    // The patch filters projected MCP connections in managed mode. Native
    // tools still need isolation and the relay must enforce revocation.
    LinuxMounts::default()
}
