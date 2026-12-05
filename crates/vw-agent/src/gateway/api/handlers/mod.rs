//! 网关宿主处理器入口：组合领域模块并重导出路由注册所需入口。
//!
//! 业务实现及共享状态由领域模块和下层库持有。入口保留在宿主，避免单独建库
//! 引入跨领域处理器依赖。

pub mod config;

/// 身份认证路由处理器模块
pub mod auth;

/// Channel QR-code authorization handlers.
pub(crate) mod channel_qr;

/// Gateway-owned CLI workbench sessions.
pub(crate) mod cli_workbench;

/// Agent Scheduler 路由处理器模块
pub mod agent_scheduler;

/// Desktop 本地状态网关化处理器模块
pub mod desktop;

/// Gateway skills 目录处理器模块
pub(crate) mod desktop_skills;

// Desktop installation handlers are composed by gateway-desktop.
/// Gateway 插件目录与本地管理处理器模块
pub(crate) mod plugins;

/// Gateway plugin hook management and command audit handlers.
pub(crate) mod hooks;

/// 统一技能市场只读 API 处理器模块
pub(crate) mod skill_market;

/// SHIJU account gateway API handlers.
pub(crate) mod shiju_account;
pub(crate) mod shiju_apps;
pub(crate) mod shiju_skills;

pub mod cron;

pub mod integrations;

/// 文件与搜索路由处理器模块
pub mod file;

/// Git 路由处理器模块（commit/merge 走 git2）
pub mod git;

// `/v1/git/command` is composed inside gateway-git.

/// 全局网关路由处理器模块
pub mod global;

/// 知识库路由处理器模块
pub mod knowledge;

/// 实例相关路由处理器模块
pub mod instance;

pub mod memory;

/// MCP 检查处理器模块
pub mod mcp;
mod mcp_host;

/// 杂项元数据路由处理器模块
pub mod misc;

/// 权限请求路由处理器模块
pub mod permission;

/// 项目管理路由处理器模块
pub mod project;
pub mod worktree_management;

/// Provider 路由处理器模块
pub mod provider;

/// PTY 路由处理器模块
pub mod pty;

/// 问题请求路由处理器模块
pub mod question;

/// 可恢复 SSE 运行存储。
pub(super) mod resumable_stream;

/// Session 路由处理器模块
pub mod session;

pub mod status;

/// 任务池 worktree 池路由处理器模块
pub mod task_pool;

/// 任务生命周期 workflow 路由处理器模块
pub mod task_lifecycle;

/// 聊天工作流执行（task-plan-run）SSE 路由处理器模块
pub mod task_plan_run;

pub mod tools;

/// Workflow 执行路由处理器模块
pub mod workflow;

/// 重新导出配置处理器
///
/// - `handle_api_config_get`: 获取当前配置（GET /api/config）
/// - `handle_api_config_put`: 更新配置（PUT /api/config）
pub use config::{handle_api_config_get, handle_api_config_put};

/// 重新导出定时任务处理器
///
/// - `handle_api_cron_add`: 添加新的定时任务（POST /api/cron）
/// - `handle_api_cron_delete`: 删除指定定时任务（DELETE /api/cron/:id）
/// - `handle_api_cron_list`: 列出所有定时任务（GET /api/cron）
/// - `handle_api_cron_runs`: 列出任务执行历史（GET /api/cron/:id/runs）
/// - `handle_api_cron_update`: 更新指定定时任务（PATCH /api/cron/:id）
pub use cron::{
    handle_api_cron_add, handle_api_cron_delete, handle_api_cron_history, handle_api_cron_list,
    handle_api_cron_preview, handle_api_cron_wecom_binding, handle_api_cron_run, handle_api_cron_runs, handle_api_cron_update,
};

/// 重新导出集成管理处理器
///
/// - `handle_api_integrations`: 获取集成列表（GET /api/integrations）
/// - `handle_api_integrations_settings`: 获取/更新集成设置
/// - `handle_api_integration_credentials_put`: 更新集成凭证（PUT /api/integrations/:id/credentials）
pub use integrations::{
    handle_api_integration_credentials_put, handle_api_integrations,
    handle_api_integrations_settings,
};

/// 重新导出记忆存储处理器
///
/// - `handle_api_memory_store`: 存储新记忆（POST /api/memory）
/// - `handle_api_memory_list`: 列出记忆条目（GET /api/memory）
/// - `handle_api_memory_delete`: 删除指定记忆（DELETE /api/memory/:id）
pub use memory::{handle_api_memory_delete, handle_api_memory_list, handle_api_memory_store};

/// 重新导出 MCP 检查处理器
pub use mcp::{handle_api_mcp_app_call, handle_api_mcp_inspect};

/// 重新导出系统状态处理器
///
/// - `handle_api_health`: 健康检查端点（GET /api/health）
/// - `handle_api_status`: 系统运行状态（GET /api/status）
pub use status::{handle_api_health, handle_api_status};

/// 重新导出任务池 worktree pool 处理器
pub use task_pool::{
    handle_api_task_pool_worktree_acquire, handle_api_task_pool_worktree_maintain,
    handle_api_task_pool_worktree_merge_lock, handle_api_task_pool_worktree_merge_unlock,
    handle_api_task_pool_worktree_recycle, handle_api_task_pool_worktree_release,
    handle_api_task_pool_worktree_slot_recycle, handle_api_task_pool_worktree_snapshot,
};

/// 重新导出工具管理处理器
///
/// - `handle_api_tools`: 获取可用工具列表（GET /api/tools）
/// - `handle_api_doctor`: 系统诊断（GET /api/doctor）
pub use tools::{handle_api_doctor, handle_api_tools};

#[cfg(test)]
mod dynamic_tools_tests;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod dynamic_tools;

pub use gateway_agent_apps::agent_apps_error as agent_apps_error;
// Icon error tests live with gateway-agent-apps.

#[cfg(test)]
mod agent_apps_read_tests;

pub(crate) mod agent_apps;

pub(crate) mod agent_apps_auth_read;
#[cfg(all(test, target_os = "macos"))]
mod agent_apps_auth_read_tests;

mod agent_apps_auth_start;
#[cfg(all(test, target_os = "macos"))]
mod agent_apps_auth_start_tests;

#[cfg(all(test, target_os = "macos"))]
mod agent_apps_acceptance_tests;

pub(crate) mod app_providers;

// Real host routing and authentication contracts.
#[cfg(test)]
mod app_providers_tests;

pub(crate) mod model_catalog;
#[cfg(all(test, target_os = "macos"))]
mod model_catalog_acceptance_tests;
// Model catalog edits are composed inside gateway-model.

// Discovery routes live in gateway-model; host integration tests stay here.



mod aggregation_omo;
#[cfg(all(test, target_os = "macos"))]
mod aggregation_omo_tests;
#[cfg(any(test, not(target_os = "macos")))]
pub(crate) use gateway_aggregation::aggregation_omp as aggregation_omp;
#[cfg(any(test, not(target_os = "macos")))]
pub(crate) use gateway_aggregation::aggregation_pi as aggregation_pi;


/// Authenticated recording transcription.
pub(crate) mod voice;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod media;
#[cfg(test)]
pub(crate) mod voice_handoff;
#[cfg(test)]
#[path = "../../../../../libs/gateway-voice/src/host_tests/voice_handoff_session_tests.rs"]
mod voice_handoff_session_tests;

#[cfg(all(test, target_os = "macos"))]
mod aggregation_omp_tests;




#[cfg(target_os = "macos")]
pub(crate) mod agent_apps_diagnostics;
#[cfg(all(test, target_os = "macos"))]
mod agent_apps_diagnostics_acceptance_tests;
#[cfg(all(test, target_os = "macos"))]
mod agent_apps_diagnostics_tests;
#[cfg(all(test, target_os = "macos"))]
mod diagnostic_gateway_fixture;


#[cfg(test)]
mod voice_settings;








#[cfg(unix)]
pub(crate) mod computer_control;
// Computer-control policy tests are registered by gateway-computer-control.

pub(crate) mod project_profiles;

pub(crate) mod external_sessions;

pub(crate) mod usage;

#[cfg(test)]
mod cli_workbench_tests;
