//! 会话领域模块入口，集中声明会话运行、提示词、状态同步和 UI 持久化相关子模块。

/// Server-owned immutable session identity and defaults.
pub(crate) mod agent_binding;
/// 声明委托能力的纯策略解析器。
pub(crate) mod capability_policy;
#[cfg(test)]
#[path = "capability_policy_tests.rs"]
mod capability_policy_tests;
/// 声明持久化子会话执行子模块。
pub mod child_agent;
#[cfg(test)]
#[path = "child_agent_tests.rs"]
mod child_agent_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod codex_alignment_tests;
pub mod compaction;
pub(crate) mod compaction_checkpoint;
pub(crate) mod compaction_summary;
/// 声明临时模型上下文装配器，避免 AGENTS 进入可见聊天记录。
pub mod context_injection;
/// Persisted inherited boundary and execution latch for turn forks.
pub(crate) mod fork_execution;
pub mod instruction;
/// 声明 instruction discovery 子模块，集中确定 AGENTS 文件的来源与优先级。
pub mod instruction_discovery;
pub mod llm;
/// 声明 LLM 原始记录的增量模型与重建器。
pub mod llm_raw;

pub mod message;
pub mod processor;
pub mod prompt;
pub mod retry;
pub mod revert;
/// 声明可供协议适配器和 Gateway 复用的会话运行时边界。
pub mod runtime;
pub mod session;
pub(crate) mod session_io;
pub(crate) mod skill_checkpoint;
pub mod status;
/// 声明 store 子模块，提供原生全局数据库会话持久化。
#[cfg(not(target_arch = "wasm32"))]
pub mod store;
pub mod summary;
pub mod system;
/// 声明可见任务会话的运行状态协调器。
pub(crate) mod task_session;
// Task-session coordinator tests are registered by session-engine::task_session.
pub mod title;
pub mod todo;
pub mod ui_config;
pub mod ui_store;
pub mod ui_types;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod dynamic_tool_store_tests;

/// Host-controlled durable dynamic tool replacement.
#[cfg(not(target_arch = "wasm32"))]
pub mod dynamic_tool_store;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod dynamic_tool_acceptance_tests;
