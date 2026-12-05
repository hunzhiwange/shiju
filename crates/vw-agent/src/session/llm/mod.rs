//! LLM 会话入口，组合消息构建、提示词请求、流式响应及工具调用适配。
//! ACP 与 AI SDK 后端仅在非 WASM 平台启用。

mod logging;
mod messages;
mod model_selector;
#[cfg(test)]
mod model_selector_tests;
mod options;
pub(crate) mod prompt;
mod stream;
#[cfg(test)]
#[path = "../../../../libs/llm-runtime/tests/host_suites/tests.rs"]
mod tests;
mod types;

#[cfg(not(target_arch = "wasm32"))]
mod acp;
#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
pub(crate) use acp::preflight_linux_reviewed_mcp;
#[cfg(target_os = "macos")]
pub(crate) use acp::AcpRuntimeHost;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod employee_context;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use acp::controls::{
    annotate_model_source as annotate_acp_model_source, read as read_acp_session_options,
    select as select_acp_session_option,
};
#[cfg(not(target_arch = "wasm32"))]
mod aisdk;

pub use messages::has_tool_calls;
pub use model_selector::{
    AutoModelSelectionRequest, ModelCandidate, ModelReference, ModelSelectionDecision,
    ModelSelectionError, ModelSelectionSource, ModelTaskProfile, select_auto_model,
};
#[cfg(test)]
pub(crate) use prompt::model_limit_for_request;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use prompt::resolve_auto_model;
pub(crate) use prompt::stream_chat_with_tools_for_session_with_abort;
pub(crate) use prompt::{acp_model_source, is_acp_model};
pub use prompt::{
    send_prompt, stream_chat_with_tools, stream_chat_with_tools_for_session, stream_prompt,
    stream_prompt_with_tools,
};
pub use stream::stream;
pub use types::{
    AgentInfo, Error, PromptStreamEvent, StreamEvent, StreamInput, ToolCall, ToolCallKind,
};

#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub(crate) use types::catalog_error_string;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use types::{catalog_error_string, prevent_error_replay};

#[cfg(test)]
pub(crate) mod recovery_test_support;

pub(crate) use acp::{
    lifecycle::locked_model as locked_acp_model,
    source_selection::select as select_acp_model_source,
    source_selection::validate as validate_acp_model_source,
};

#[cfg(not(target_arch = "wasm32"))]
pub mod native_tools;
