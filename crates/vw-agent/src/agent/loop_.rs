pub mod approval;

pub use agent_loop::context;

pub mod core;

pub mod execution;

pub mod history;

pub use agent_loop::instructions;

pub use agent_loop::parsing;

pub use agent_loop::progress;

pub mod query_engine;

pub mod runner;

pub use agent_loop::utils;

#[cfg(test)]
mod tests;

pub use runner::process_message;

#[cfg(test)]
pub(crate) use core::tools_to_openai_format;

#[cfg(test)]
pub(crate) use core::{
    DEFAULT_MAX_HISTORY_MESSAGES, DEFAULT_MAX_ITERATIONS, autosave_memory_key,
    build_native_assistant_history, looks_like_unverified_action_completion_without_tool_call,
};
#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub(crate) use core::run_tool_call_loop;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use core::{
    ToolLoopCancelled, is_tool_iteration_limit_error, is_tool_loop_cancelled, run_tool_call_loop,
};

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use instructions::{
    build_shell_policy_instructions, build_tool_instructions_from_specs,
};

#[cfg(test)]
pub(crate) use parsing::{
    ParsedToolCall, default_param_for_tool, detect_tool_call_parse_issue, parse_arguments_value,
    parse_glm_shortened_body, parse_glm_style_tool_calls, parse_perl_style_tool_calls,
    parse_structured_tool_calls, parse_tool_call_value, parse_tool_calls,
    parse_tool_calls_from_json_value,
};

pub(crate) use progress::{DRAFT_CLEAR_SENTINEL, DRAFT_PROGRESS_SENTINEL, DRAFT_WS_EVENT_SENTINEL};

pub(crate) use utils::scrub_credentials;

#[cfg(test)]
pub(crate) use history::{apply_compaction_summary, build_compaction_transcript, trim_history};

#[cfg(test)]
pub(crate) use context::build_context;

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use approval::NonCliApprovalContext;

#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use core::run_tool_call_loop_with_non_cli_approval_context;

pub use parsing::extract_json_values;
