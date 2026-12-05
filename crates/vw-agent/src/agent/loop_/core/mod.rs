//! 代理循环的宿主能力绑定；共享历史、超时与迭代规则由 agent-loop 持有。

mod constants;
mod errors;
mod history;
pub(crate) mod skills;
mod timeouts;
mod tool_loop;
mod turn;


pub use errors::is_tool_iteration_limit_error;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use errors::{ToolLoopCancelled, is_tool_loop_cancelled};
pub use tool_loop::run_tool_call_loop;
pub(crate) use tool_loop::run_tool_call_loop_with_skills;
pub(crate) use turn::agent_turn;
#[cfg(test)]
pub(crate) use turn::run_tool_call_loop_with_non_cli_approval_context;

pub use constants::AUTOSAVE_MIN_MESSAGE_CHARS;
pub use history::autosave_memory_key;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use history::build_native_assistant_history;
pub use timeouts::{effective_message_timeout_secs, message_timeout_budget_secs};

#[cfg(test)]
pub(crate) use constants::DEFAULT_MAX_HISTORY_MESSAGES;
#[cfg(test)]
pub(crate) use constants::DEFAULT_MAX_ITERATIONS;
#[cfg(test)]
pub(crate) use history::tools_to_openai_format;
#[cfg(test)]
pub(crate) use tool_loop::looks_like_unverified_action_completion_without_tool_call;
