//! 会话处理器宿主入口，协调 LLM 调用、工具执行、上下文预取与会话持久化。
//! 主循环由 `session-engine` 执行，宿主提供项目作用域及运行时绑定。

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
mod todos;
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

/// 宿主集成测试保持处理器模块绑定，纯待办测试位于 session-engine。
#[cfg(test)]
#[path = "../../../../libs/session-engine/tests/host_suites/processor_tests.rs"]
mod tests;
