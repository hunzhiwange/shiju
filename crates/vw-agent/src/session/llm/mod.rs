//! LLM（大语言模型）会话管理模块
//!
//! 本模块提供与大语言模型交互的核心功能，包括：
//! - 消息构建与管理
//! - 提示词发送与流式响应
//! - 工具调用支持
//! - 日志记录与配置选项
//!
//! ## 主要组件
//!
//! - **messages**: 消息处理，包含工具调用检测等功能
//! - **prompt**: 提示词发送核心逻辑，支持普通模式和工具模式
//! - **stream**: 流式响应处理
//! - **options**: LLM 调用选项配置
//! - **logging**: 日志记录功能
//! - **types**: 核心类型定义（错误、流事件、工具调用等）
//! - **aisdk**: AI SDK 集成（仅非 WASM 平台）
//!
//! ## 使用示例
//!
//! ```ignore
//! use crate::app::agent::session::llm::{send_prompt, stream_prompt_with_tools};
//!
//! // 发送普通提示词
//! let response = send_prompt(prompt, provider).await?;
//!
//! // 发送带工具支持的流式提示词
//! let stream = stream_prompt_with_tools(prompt, provider, tools).await?;
//! ```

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
pub(crate) use acp::preflight_auggie_reviewed_mcp;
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
