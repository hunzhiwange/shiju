//! Auggie's GNU/Linux model driver slot.
use super::LinuxDriver;

pub(super) fn driver() -> Option<LinuxDriver> {
    // The candidate MCP overlay carries a call ID but has no reviewed Linux
    // launcher. The existing Auggie host isolation requires Darwin sandbox-exec.
    None
}
