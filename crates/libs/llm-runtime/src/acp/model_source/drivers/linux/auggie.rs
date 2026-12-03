//! Auggie's GNU/Linux model driver slot.
use super::LinuxDriver;

pub(super) fn driver() -> Option<LinuxDriver> {
    // Unix launch and strict approvals have shared entry points. Enabling this
    // still requires a reviewed install, library closure and session-staged
    // runtime accepted by the registry, plus per-architecture runtime evidence.
    None
}
