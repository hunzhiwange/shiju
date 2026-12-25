pub use tool_shell::shell::{ast, compound, path, permissions, readonly, security, sed};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod processes;
#[cfg(not(target_arch = "wasm32"))]
pub use processes::shutdown_shell_processes;
#[cfg(not(target_arch = "wasm32"))]
pub mod session_tools;
pub type ShellTool = tool_shell::ShellTool<crate::tools::context::AgentContextHost>;
#[cfg(test)]
use super::traits::Tool;
#[cfg(test)]
use agent_security::{AutonomyLevel, SecurityPolicy};
#[cfg(test)]
use serde_json::json;
#[cfg(test)]
use std::{path::Path, sync::Arc, time::Duration};
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use tool_shell::shell::{
    allowed_shell_env_value, apply_allowed_shell_environment, collect_allowed_shell_env_vars,
};
#[cfg(all(test, unix))]
mod long_running_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod session_tools_tests;
