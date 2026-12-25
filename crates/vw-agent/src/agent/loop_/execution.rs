#[cfg(test)]
use super::parsing::ParsedToolCall;
#[cfg(test)]
use crate::tools::Tool;
#[cfg(test)]
use crate::{
    observability::{Observer, ObserverEvent},
    tools::{ToolResult, ToolUseContext},
};
#[cfg(test)]
use agent_loop::core::errors::ToolLoopCancelled;
pub use agent_loop::execution::ToolExecutionOutcome;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use agent_loop::execution::schedule_parsed_tool_batches as schedule_tool_batches;
pub(crate) use agent_loop::execution::{execute_tools_parallel, execute_tools_sequential};
#[cfg(test)]
use std::{sync::Arc, time::Duration};
#[cfg(test)]
use tokio_util::sync::CancellationToken;
#[cfg(test)]
#[path = "../../../../libs/agent-loop/src/execution_tests.rs"]
mod execution_tests;
