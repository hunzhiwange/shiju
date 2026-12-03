//! Auggie's GNU/Linux session mount slot.
use super::LinuxMounts;

pub(super) fn mounts() -> LinuxMounts {
    // The shared snapshot and strict call-ID consumer are wired for candidates.
    // No registry-reviewed Linux runtime/staging contract is available yet.
    LinuxMounts::default()
}
