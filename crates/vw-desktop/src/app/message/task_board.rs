use crate::app::components::text_editor_context_menu::{
    focus_editor_task, paste_action, paste_task, selection_copy_task, selection_cut_task,
    selection_delete_task,
};
use crate::app::task::{
    Task, TaskStatus,
};

mod advanced_filter;
mod helpers;
mod message;
mod update;
pub(in crate::app) use update::is_supported_image_attachment;
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) use update::read_clipboard_for_attachments;
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) use update::{decode_inline_image, prepare_file, preview_bytes, save_bytes};
mod work_view_prefs;

pub(crate) use helpers::{
    next_agent_scheduler_status_generation, resolve_task_board_scheduler_scope,
    resolve_task_board_scheduler_scope_with_client, sync_task_board_gateway_snapshot,
    sync_task_logs_editor,
};
pub use message::TaskBoardMessage;
pub(crate) use message::WorktreePoolMaintenanceOutcome;
pub(crate) use update::{
    HistoryPage, activate_tab, close_tab, history_navigation_blocked, list_bulk_delete_count,
    list_bulk_parent_candidates, list_bulk_parent_open,
};
pub(in crate::app) use work_view_prefs::filter as work_filter_draft;
pub use update::update;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use update::home_project;
pub(crate) use update::accepts_task_mode_selection;
pub(in crate::app) use update::project_lead_member;
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) use update::shift_project_calendar_month;

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) async fn fetch_task_attachment(
    gateway: &vw_gateway_client::GatewayClient,
    scope: &vw_api_agent_scheduler::AgentSchedulerScopeDto,
    task: &str,
    attachment: &vw_api_agent_scheduler::AgentSchedulerTaskAttachmentDto,
    incomplete: &str,
) -> Result<Vec<u8>, String> {
    let client = gateway_scheduler::GatewaySchedulerClient::new(gateway.transport().clone());
    let content =
        client.agent_scheduler_download_task_attachment(scope, task, &attachment.id).await?;
    if content.len() as i64 != attachment.size_bytes {
        return Err(incomplete.into());
    }
    Ok(content)
}

pub(crate) const TAB_ID: &str = "task_board";

impl crate::app::App {
    pub(crate) fn task_board_active(&self) -> bool {
        crate::app::resource_tabs::apps::content_screen(self) == crate::app::Screen::TaskBoard
    }
}

pub(in crate::app) fn attachment_link(input: &str) -> Option<String> {
    let value = input.trim();
    if value.len() > 2048 || value.chars().any(char::is_control) {
        return None;
    }
    let url = reqwest::Url::parse(value).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.to_string())
}

#[cfg(test)]
#[path = "task_board_tests.rs"]
mod task_board_tests;
