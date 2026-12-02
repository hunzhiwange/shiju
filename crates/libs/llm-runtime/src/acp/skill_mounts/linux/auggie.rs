//! Auggie's GNU/Linux session mount slot.
use super::LinuxMounts;

pub(super) fn mounts() -> LinuxMounts {
    // The selected view and MCP projection require a Linux process boundary
    // and a revocable consumer of the overlay's call ID.
    LinuxMounts::default()
}
