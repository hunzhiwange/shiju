pub mod config;

pub mod auth;

pub(crate) mod channel_qr;

pub(crate) mod cli_workbench;

pub mod agent_scheduler;

pub mod desktop;

pub(crate) mod desktop_skills;

pub(crate) mod plugins;

pub(crate) mod hooks;

pub(crate) mod skill_market;

pub(crate) mod shiju_account;
pub(crate) mod shiju_apps;
pub(crate) mod shiju_skills;

pub mod cron;

pub mod integrations;

pub mod file;

pub mod git;

pub mod global;

pub mod knowledge;

pub mod instance;

pub mod memory;

pub mod mcp;
mod mcp_host;

pub mod misc;

pub mod permission;

pub mod project;
pub mod worktree_management;

pub mod provider;

pub mod pty;

pub mod question;

pub(super) mod resumable_stream;

pub mod session;

pub mod status;

pub mod task_pool;

pub mod task_lifecycle;

pub mod task_plan_run;

pub mod tools;

pub mod workflow;

pub use config::{handle_api_config_get, handle_api_config_put};

pub use cron::{
    handle_api_cron_add, handle_api_cron_delete, handle_api_cron_history, handle_api_cron_list,
    handle_api_cron_preview, handle_api_cron_wecom_binding, handle_api_cron_run, handle_api_cron_runs, handle_api_cron_update,
};

pub use integrations::{
    handle_api_integration_credentials_put, handle_api_integrations,
    handle_api_integrations_settings,
};

pub use memory::{handle_api_memory_delete, handle_api_memory_list, handle_api_memory_store};

pub use mcp::{handle_api_mcp_app_call, handle_api_mcp_inspect};

pub use status::{handle_api_health, handle_api_status};

pub use task_pool::{
    handle_api_task_pool_worktree_acquire, handle_api_task_pool_worktree_maintain,
    handle_api_task_pool_worktree_merge_lock, handle_api_task_pool_worktree_merge_unlock,
    handle_api_task_pool_worktree_recycle, handle_api_task_pool_worktree_release,
    handle_api_task_pool_worktree_slot_recycle, handle_api_task_pool_worktree_snapshot,
};

pub use tools::{handle_api_doctor, handle_api_tools};

#[cfg(test)]
mod dynamic_tools_tests;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod dynamic_tools;

pub use gateway_agent_apps::agent_apps_error as agent_apps_error;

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

#[cfg(test)]
mod app_providers_tests;

pub(crate) mod model_catalog;
#[cfg(all(test, target_os = "macos"))]
mod model_catalog_acceptance_tests;



mod aggregation_omo;
#[cfg(all(test, target_os = "macos"))]
mod aggregation_omo_tests;
#[cfg(any(test, not(target_os = "macos")))]
pub(crate) use gateway_aggregation::aggregation_omp as aggregation_omp;
#[cfg(any(test, not(target_os = "macos")))]
pub(crate) use gateway_aggregation::aggregation_pi as aggregation_pi;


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

pub(crate) mod project_profiles;

pub(crate) mod external_sessions;

pub(crate) mod usage;

#[cfg(test)]
mod cli_workbench_tests;
