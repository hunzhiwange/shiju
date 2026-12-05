//! Agent 应用组合入口。
//!
//! 组装启动、运行时服务和宿主依赖，并保留公共兼容路径。
//! 业务类型、状态及执行算法由 `crates/libs` 中的领域库持有。
//! CLI 命令契约统一重导出自 `agent-cli-types`。

#![warn(clippy::all, clippy::pedantic)]
#![allow(
    // 保留历史 lint 豁免，便于分批收敛。
    clippy::all,
    clippy::pedantic,
    clippy::assigning_clones,
    clippy::bool_to_int_with_if,
    clippy::case_sensitive_file_extension_comparisons,
    clippy::cast_possible_wrap,
    clippy::doc_markdown,
    clippy::doc_link_with_quotes,
    clippy::field_reassign_with_default,
    clippy::float_cmp,
    clippy::format_push_string,
    clippy::implicit_clone,
    clippy::items_after_statements,
    clippy::collapsible_if,
    clippy::map_unwrap_or,
    clippy::doc_lazy_continuation,
    clippy::needless_range_loop,
    clippy::trim_split_whitespace,
    clippy::match_same_arms,
    clippy::manual_repeat_n,
    clippy::cast_possible_truncation,
    clippy::needless_lifetimes,
    clippy::struct_excessive_bools,
    clippy::map_identity,
    clippy::needless_return,
    clippy::nonminimal_bool,
    clippy::unnecessary_filter_map,
    clippy::needless_borrowed_reference,
    clippy::manual_let_else,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::module_name_repetitions,
    clippy::module_inception,
    clippy::must_use_candidate,
    clippy::new_without_default,
    clippy::needless_pass_by_value,
    clippy::needless_raw_string_hashes,
    clippy::redundant_closure_for_method_calls,
    clippy::return_self_not_must_use,
    clippy::similar_names,
    clippy::single_match_else,
    clippy::struct_field_names,
    clippy::too_many_lines,
    clippy::unused_async,
    clippy::large_futures,
    clippy::uninlined_format_args,
    clippy::unnecessary_cast,
    clippy::unnecessary_lazy_evaluations,
    clippy::unnecessary_literal_bound,
    clippy::unnecessary_map_or,
    clippy::unused_self,
    clippy::cast_precision_loss,
    clippy::unnecessary_wraps,
    dead_code
)]
#![cfg_attr(test, allow(unused_imports))]
#![recursion_limit = "256"]

pub mod acp;
pub mod agent;
pub mod agent_apps;

// 应用兼容层（为拆分期保留旧路径）
pub(crate) mod app;

pub use agent_approval as approval;
pub use agent_auth as auth;

pub use agent_bus as bus;

pub mod channels;
pub mod computer_control;

pub mod config;

pub mod command;

pub mod cron;

pub mod daemon;

pub mod doctor;

pub mod env;

pub use agent_files as file;

pub use runtime_flags as flag;

#[cfg(not(target_arch = "wasm32"))]
pub mod format;

#[cfg(not(target_arch = "wasm32"))]
pub mod gateway;

pub use goal_engine as goals;

// 全局路径（与独立库共用进程级缓存）
pub use agent_paths as global;

#[cfg(not(target_arch = "wasm32"))]
pub mod global_database;

pub(crate) use agent_health as health;

pub mod hooks;

pub mod identity;

pub use ordered_id as id;

pub use agent_installation as installation;

pub use agent_integrations as integrations;

pub use agent_memory as memory;

#[cfg(not(target_arch = "wasm32"))]
pub mod knowledge;

#[cfg(not(target_arch = "wasm32"))]
pub mod mcp;

pub(crate) mod migration;

pub(crate) mod multimodal;

pub use agent_observability as observability;

pub use ::patch::patch as patch;

pub mod permission;

// 插件包清单解析与静态审计
pub mod plugins;

// 基于 git2 的只读仓库发现
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod git_repository;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod package_boundaries;

pub mod project;

// Provider 抽象兼容层
#[cfg(not(target_arch = "wasm32"))]
pub mod model_relay;
pub mod provider;

pub mod providers;

#[cfg(not(target_arch = "wasm32"))]
pub mod pty;

pub mod question;

pub mod runtime;

pub use agent_scheduler_core as scheduler;

#[cfg(not(target_arch = "wasm32"))]
pub mod agent_scheduler;

pub mod security;

pub use agent_service as service;

/// SHIJU upstream integrations.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod shiju;

pub mod session;

pub use shell_command as shell;

pub mod skill;

pub use skill_forge as skillforge;

pub mod skills;

pub mod snapshot;

pub use agent_storage as storage;

pub use ::task_worktree_pool;

pub mod task_lifecycle;

// 聊天工作流执行（tasks.json 调度）
pub mod task_plan_run;

pub use agent_util::test_capabilities as test_capabilities;

#[cfg(test)]
pub(crate) mod test_support {
    use std::sync::{Mutex, OnceLock};

    pub(crate) fn global_env_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    pub(crate) fn global_runtime_proxy_lock() -> &'static tokio::sync::Mutex<()> {
        static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        &LOCK
    }

    pub(crate) fn global_async_env_lock() -> &'static tokio::sync::Mutex<()> {
        static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        &LOCK
    }
}

pub mod tools;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use agent_tunnel as tunnel;

pub mod update;

pub mod util;

pub mod worktree;

// Dify Workflow 执行
#[cfg(not(target_arch = "wasm32"))]
pub mod workflow;

pub use agent_cli_types::{
    ChannelCommands, CronCommands, IntegrationCommands, MemoryCommands, MigrateCommands,
    PluginCommands, ServiceCommands, SkillCommands,
};
pub use config::Config;
pub use health::initialize_runtime_build_id;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

// 调度策略测试归 task-scheduler::policy_tests。

pub use app_provider_services as app_providers;

pub(crate) mod usage_bridge;
