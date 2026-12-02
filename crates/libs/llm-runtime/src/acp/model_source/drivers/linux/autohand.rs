//! AutoHand's GNU/Linux model driver slot.
use super::LinuxDriver;

pub(super) fn driver() -> Option<LinuxDriver> {
    // The locked installer is reviewed for CLI-local use. The private OpenAI
    // profile alone does not confine native processes or their network access.
    None
}
