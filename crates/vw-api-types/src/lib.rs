//! VibeWindow 跨前后端、网关、桌面端与代理运行时的 API 类型兼容重导出。
//!
//! API 边界类型应保持可序列化、易跨语言消费，不承载隐式业务逻辑；
//! ID 使用新类型包装，降低字符串误用风险。

pub mod acp_model_source;
pub mod acp_session;
pub mod agent_apps;
pub mod agent_apps_auth;
pub mod agent_apps_diagnostics;
pub mod agent_scheduler;
pub mod apps_usage;
pub mod chat;
pub mod cli_workbench;
pub mod common;
pub mod computer_control;
pub mod error;
pub mod external_session;
pub mod file;
pub mod git;
pub mod hermes_memory;
pub mod id;
pub mod knowledge;
pub mod mcp;
pub mod mcp_app_network;
pub mod mcp_management;
pub mod openclaw_settings;
pub mod project;
pub mod project_profiles;
pub mod provider;
pub mod question;
pub mod session;
pub mod settings;
pub mod task;
pub mod task_lifecycle;
pub mod todo;
pub mod tools;
pub mod usage;
pub mod voice;
pub mod workflow;
pub mod worktree;


pub use vw_api_chat_identity::ReasoningEffortDto;
pub use common::*;
pub use error::*;
pub use id::*;

#[cfg(test)]
mod acp_model_source_tests;



pub mod app_providers;

pub mod model_catalog;






pub mod workspace_memory;

pub mod hermes_dashboard;
