#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub(crate) use super::session::Session;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use super::session::{Role, Session};

pub(crate) mod context_governance;
mod helpers;
pub(crate) mod llm_messages;
pub(crate) mod llm_runner;
#[cfg(test)]
pub(crate) use llm_runner::{
    ChannelCancelStream, enqueue_test_llm_stream, register_channel_cancel_stream,
    take_test_llm_messages, test_llm_stream_guard, test_llm_stream_guard_async,
};
mod planning;
mod prefetch;
mod prompting;
mod recovery;
mod runner;
mod runner_host;
mod todo_updates;
#[cfg(test)]
#[path = "../../../../libs/session-engine/tests/host_suites/todos_tests.rs"]
mod todos_tests;
mod tools_exec;
mod turn_policy;
mod types;
mod utils;

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) use utils::compact_tool_output;

pub(crate) use prefetch::app_session_scope_from_root_async;
pub(crate) use types::ToolSessionState;

#[cfg(test)]
pub(crate) use helpers::allowed_tool_ids_for_request_from_specs;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use helpers::{allowed_tool_ids, should_execute_structured_tool_calls_locally};
pub use runner::run;
pub(crate) use runner::run_gateway_turn;
pub use types::{
    CompactionPhase, ModelRecovery, RecoveryPhase, Request, StreamEvent, ToolCallStatus, ToolEvent,
    ToolEventKind,
};

#[cfg(test)]
#[path = "../../../../libs/session-engine/tests/host_suites/processor_tests.rs"]
mod tests;
