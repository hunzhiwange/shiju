mod cli;
mod manager;
mod pending;
mod policy;
mod summary;
mod types;

pub const ACP_APPROVAL_CHANNEL: &str = "desktop-acp";

pub fn is_acp_approval_channel(channel: &str) -> bool {
    matches!(channel, "acp" | ACP_APPROVAL_CHANNEL)
}

use cli::prompt_cli_interactive;
use summary::summarize_args;

pub use manager::ApprovalManager;
pub use types::{
    ApprovalLogEntry, ApprovalRequest, ApprovalResponse, PendingApprovalError,
    PendingNonCliApprovalRequest,
};

#[cfg(test)]
#[path = "cli_tests.rs"]
mod cli_tests;
#[cfg(test)]
#[path = "manager_tests.rs"]
mod manager_tests;
#[cfg(test)]
#[path = "pending_tests.rs"]
mod pending_tests;
#[cfg(test)]
#[path = "policy_tests.rs"]
mod policy_tests;
#[cfg(test)]
#[path = "summary_tests.rs"]
mod summary_tests;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;
#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;
