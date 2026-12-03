//! Native Kimi login terminal. No executable, arguments, environment or model token is accepted.
use crate::AuthRegion;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KimiWindowsLoginRequest {
    pub region: AuthRegion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KimiWindowsLoginPhase {
    Running,
    Completed,
    Failed,
    Cancelled,
    TimedOut,
    CleanupFailed,
}

/// The output contains the user's device challenge. Keep it out of logs/history.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KimiWindowsLoginTerminal {
    pub id: String,
    pub title: String,
    pub phase: KimiWindowsLoginPhase,
    pub output: String,
    pub truncated: bool,
    pub exit_code: Option<i32>,
}

impl std::fmt::Debug for KimiWindowsLoginTerminal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KimiWindowsLoginTerminal")
            .field("phase", &self.phase)
            .field("truncated", &self.truncated)
            .finish_non_exhaustive()
    }
}
