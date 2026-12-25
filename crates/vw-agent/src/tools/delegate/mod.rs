pub type DelegateTool = tool_agents::delegate::DelegateTool<super::agent_hosts::ToolAgentHost>;
#[cfg(test)]
use super::traits::{Tool, ToolResult};
#[cfg(test)]
use config_agent::DelegateAgentConfig;
#[cfg(test)]
use std::{collections::HashMap, sync::Arc};
#[cfg(test)]
use tool_agents::delegate::DELEGATE_TIMEOUT_SECS;
#[cfg(test)]
#[path = "../../../../libs/tool-agents/src/delegate/host_agentic_tests.rs"]
mod agentic;
#[cfg(test)]
#[path = "../../../../libs/tool-agents/src/delegate/host_execution_tests.rs"]
mod execution;
#[cfg(test)]
#[path = "../../../../libs/tool-agents/src/delegate/tests.rs"]
mod tests;
