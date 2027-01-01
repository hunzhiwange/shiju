#![allow(clippy::result_large_err)]

use acp_types::*;
use acp_access_policy::{access_policy, session_mode_preference};
use acp_access_policy::{AccessPolicy, AccessPolicyReason, FullAccessSupport};
use acp_agent_registry::{agent_registry, verify_reviewed_agent_executable};
use acp_host_io::{filesystem, permissions, spawn_command_options, terminal};
use acp_host_io::permissions::PermissionConfirmation;
#[cfg(test)]
use acp_host_io::permissions::{PermissionDecision, classify_permission_decision};
#[cfg(test)]
use acp_lifecycle::{AgentLifecycleExit, AgentLifecycleSnapshot};
use acp_storage::session_persistence;

mod client;
#[cfg(target_os = "linux")]
pub mod auggie_linux_io;
pub fn droid_mcp_identity(server: &str, tool: &str) -> String {
    format!("mcp__droid__{}_{server}{tool}", server.len())
}

pub use client::HarnLinuxSession;
pub use client::OmpWindowsSession;
pub use client::{MimoWindowsSession, StakpakWindowsSession, AcpClient, AuggieSandbox, ConnectionDiagnostic, DroidSandbox, HermesSandbox, KilocodeSandbox, OpenClawSandbox, OpenCodeSandbox, SkillMountLease, VtcodeLinuxSandbox};

/// Local Claude SDK flags only. Omitted values inherit the user's settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClaudeSessionSettings {
    pub fast_mode: Option<bool>,
    pub ultracode: Option<bool>,
}

pub const CONNECTION_RELAY_ENV: &str = "VW_ACP_CONNECTION_RELAY";

pub const WORKFLOW_MCP_SERVER_NAME: &str = "shiju-workflow";
pub const WORKFLOW_MCP_STDIO_COMMAND: &str = "__workflow-mcp-stdio";
pub const WORKFLOW_MCP_URL_ENV: &str = "SHIJU_WORKFLOW_MCP_URL";
pub const WORKFLOW_MCP_TOKEN_ENV: &str = "SHIJU_WORKFLOW_MCP_TOKEN";

#[cfg(test)]
use acp_agent_registry::{
    AgentCommandSpec, built_in_agent_specs, resolve_agent_spec, resolve_agent_spec_with_overrides,
};

#[cfg(all(test, target_os = "macos", target_arch = "aarch64"))]
#[path = "client/claude_fallback_acceptance.rs"]
mod claude_fallback_acceptance;

pub type ManagedMcpApproval = std::sync::Arc<
    dyn Fn(&str, &str, &serde_json::Value, ApprovalValidity) -> bool + Send + Sync,
>;

pub type ApprovalValidity = Box<dyn Fn() -> bool + Send + Sync>;

#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub use client::SigitSkillSnapshot;
pub use client::DraftFailure;
