//! AutoHand's GNU/Linux session mount slot.
use super::LinuxMounts;

pub(super) fn mounts() -> LinuxMounts {
    LinuxMounts::default()
}
