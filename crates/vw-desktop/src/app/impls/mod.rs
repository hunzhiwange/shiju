use super::*;

pub(super) use crate::app::components;
pub(super) use crate::app::config;
pub(super) use crate::app::message;
pub(super) use crate::app::views;
pub(super) use crate::app::{
    AgentRequest, App, FocusArea, Message,
    Screen, TerminalState,
    load_recent_projects_meta,
};

mod agent_stream;
pub(crate) use agent_stream::{desktop_stream_request_id, task_plan_run_active};
mod app_basic;
mod app_init;
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) use app_init::startup::StartupConfiguration;
#[cfg(not(target_arch = "wasm32"))]
pub use app_init::startup::StartupGatewaySnapshot;
mod app_subscription;
mod app_update;
#[cfg(test)]
pub(crate) use app_update::copy_chat_message;
pub(super) use app_update::task_board_paste_shortcut;
pub(in crate::app) use app_update::wrap_for_window;
mod app_view;
mod app_view_modals;
#[cfg(test)]
pub(super) use app_view_modals::with_project_edit;
mod app_view_status;
pub(crate) use app_view_status::STATUS_BAR_HEIGHT;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod app_perf_guardrails_tests;
