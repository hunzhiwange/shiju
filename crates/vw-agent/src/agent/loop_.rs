//! 代理循环的宿主组合与兼容导出；共享编排由 agent-loop 持有。

/// 非CLI环境下的审批流程和上下文管理
pub mod approval;

/// 消息上下文构建和管理
pub use agent_loop::context;

/// 核心工具循环逻辑、历史构建和迭代控制
pub mod core;

/// 工具执行引擎（并行/顺序执行策略）
pub mod execution;

/// 对话历史管理、压缩和裁剪
pub mod history;

/// 工具和Shell策略指令构建
pub use agent_loop::instructions;

/// 工具调用解析（支持多种格式）
pub use agent_loop::parsing;

/// 草稿进度跟踪和状态管理
pub use agent_loop::progress;

/// 会话级查询引擎
pub mod query_engine;

/// 消息处理的主入口点
pub mod runner;

/// 通用工具函数
pub use agent_loop::utils;

/// 单元测试和集成测试
#[cfg(test)]
mod tests;
// Utility tests are registered by agent-loop::utils_tests.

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

// 保留供使用 super::* 的旧测试访问的导出。

/// 历史管理函数（仅供测试使用）
#[cfg(test)]
pub(crate) use history::{apply_compaction_summary, build_compaction_transcript, trim_history};

/// 上下文构建函数（仅供测试使用）
#[cfg(test)]
pub(crate) use context::build_context;

/// 非 CLI 审批上下文（供 crate 内部复用）
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use approval::NonCliApprovalContext;

/// 带 非 CLI 审批上下文的工具循环函数（仅供测试使用）
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use core::run_tool_call_loop_with_non_cli_approval_context;

pub use parsing::extract_json_values;
