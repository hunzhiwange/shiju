use crate::app::{App, Message, update_gateway_client_config};
use iced::Task;
use super::messages::{SettingsMessage};
use desktop_settings_network::message::gateway_client::{self, Effect};
use gateway_endpoint::GatewayEndpoint;

fn same_connection(left: &GatewayEndpoint, right: &GatewayEndpoint) -> bool {
    left.base_url() == right.base_url()
        && left.tenant_scope() == right.tenant_scope()
        && left.auth.as_ref().and_then(|auth| auth.skey.as_ref())
            == right.auth.as_ref().and_then(|auth| auth.skey.as_ref())
}

pub(super) fn is_current_endpoint(endpoint: &GatewayEndpoint) -> bool {
    let current = crate::app::gateway_client_endpoint();
    endpoint.user_id() == current.user_id() && same_connection(endpoint, &current)
}

pub fn update(app: &mut App, message: SettingsMessage) -> Task<Message> {
    let SettingsMessage::GatewayClient(message) = message else { return Task::none(); };
    let (draft, previous) = match gateway_client::update(&mut app.gateway_client_settings, desktop_settings_network::Message::GatewayClient(message)) {
        Effect::None => return Task::none(),
        Effect::Error(error) => return app.show_error_toast(error.display(app.general_settings.desktop_locale)),
        Effect::Save { config, previous } => (config, previous),
    };
    let old_endpoint = crate::app::gateway_client_endpoint();
    let config = match update_gateway_client_config(move |cfg| cfg.set_servers(draft.servers, draft.active_server_id)) {
        Ok(config) => config,
        Err(_) => {
            let error = gateway_client::save_failed(&mut app.gateway_client_settings, previous);
            return app.show_error_toast(error.display(app.general_settings.desktop_locale));
        }
    };
    gateway_client::save_completed(&mut app.gateway_client_settings);
    let (endpoint, save) = app.queue_gateway_client_snapshot(config);
    #[cfg(not(target_arch = "wasm32"))]
    app.startup_configuration.select_endpoint(&endpoint);
    let user_changed = old_endpoint.user_id() != endpoint.user_id();
    let connection_changed = !same_connection(&old_endpoint, &endpoint);
    let old_scope = crate::app::config::preferences_scope(&old_endpoint);
    let leave_project = if old_scope != crate::app::config::preferences_scope(&endpoint) {
        crate::app::session_actions::reset_scope(app);
        app.session_state.session_knowledge.clear();
        for runtime in app.session_state.session_runtime_states.values_mut() {
            runtime.tool_selector.knowledge = Default::default();
        }
        app.navigation_panels.tab_context_menu = None;
        if let Some(fields) =
            app.desktop_preferences_persistence.edited_desktop_fields.get_mut(&old_scope)
        {
            fields.remove(gateway_desktop_settings::OPEN_PROJECT_TABS_PREF_KEY);
            fields.remove(gateway_desktop_settings::OPEN_TAB_LAYOUT_PREF_KEY);
        }
        let removed_resource = crate::app::resource_tabs::clear_for_gateway_change(app);
        if app.clear_main_tabs() || removed_resource {
            crate::app::message::view::panel::tabs::update(
                app,
                crate::app::message::ViewMessage::GoHome,
            )
        } else {
            Task::none()
        }
    } else {
        Task::none()
    };
    let preferences = if connection_changed || user_changed {
        app.session_state.session_previews.clear();
        app.subagents.clear();
        app.task_board.work_sidebar_projects.clear();
        app.task_board.work_sidebar_opening_task = None;
        app.task_board.clear_work_project_snapshots();
        app.task_board.work_snapshot_project_id = None;
        app.task_board.scheduler_dispatch_enabled = None;
        app.task_board.scheduler_dispatch_request = None;
        app.task_board.scheduler_dispatch_refresh_at_ms = 0;
        app.task_board.task_board_workflow_generation =
            crate::app::message::task_board::next_agent_scheduler_status_generation();
        #[cfg(not(target_arch = "wasm32"))]
        crate::app::cli_workbench::recovery::endpoint_changed(app);
        app.agents_settings.gateway_changed();
        app.acp_settings.gateway_changed();
        app.native_cli.gateway_changed();
        let archived = super::archived_chats::gateway_changed(app);
        app.session_state.last_llm_full_access = None;
        app.reset_draft_full_access();
        let worktrees = crate::app::message::project_worktrees::gateway_changed(app);
        let task_board = if app.navigation_tabs.screen == crate::app::Screen::TaskBoard {
            Task::done(Message::TaskBoard(Box::new(crate::app::message::TaskBoardMessage::LoadTasks)))
        } else {
            Task::none()
        };
        Task::batch([
            archived,
            worktrees,
            task_board,
            app.reload_project_chat_preferences(true),
            crate::app::config::load_scoped_desktop_preferences(endpoint.clone()),
            crate::app::project_order::ensure_loaded(app, endpoint.clone()),
            #[cfg(not(target_arch = "wasm32"))]
            crate::app::workbench_projects::ensure_project_catalog(app),
        ])
    } else {
        Task::none()
    };
    let named_user = endpoint.user_id().as_ref() != vw_api_transport::DEFAULT_USER_ID;
    let sessions = if user_changed || (named_user && connection_changed) {
        app.session_state.gateway_user_generation = app.session_state.gateway_user_generation.wrapping_add(1);
        app.session_state.agent_stream_id = app.session_state.agent_stream_id.wrapping_add(1);
        app.session_state.active_session_id = None;
        app.session_state.parked_project_tab_sessions.clear();
        app.session_state.session_view_cache.gateway_changed();
        app.session_state.session_chat_cache.clear();
        app.session_state.session_chat_message_id_cache.clear();
        app.session_state.session_runtime_states.clear();
        app.session_state.session_history_reset_boundaries = Default::default();
        app.session_state.session_reasoning_efforts.clear();
        app.session_state.pending_question_tool_calls.clear();
        app.session_state.question_modal_request_id = None;
        app.session_state.question_modal_request = None;
        app.session_state.question_modal_requests.clear();
        app.session_state.question_modal_answers.clear();
        app.session_state.question_modal_custom.clear();
        app.session_state.permission_modal_request_id = None;
        app.session_state.permission_modal_request = None;
        app.session_state.permission_modal_requests.clear();
        app.session_state.paged_chat_timeline = None;
        app.close_session_transient_ui();
        app.workspace_state.project_sessions.clear();
        app.workspace_state.project_sessions_loading.clear();
        app.workspace_state.project_session_load_counts.clear();
        app.workspace_state.session_tree_expanded.clear();
        app.reload_sessions_for_project(app.navigation_tabs.project_path.clone())
    } else {
        Task::none()
    };
    #[cfg(not(target_arch = "wasm32"))]
    let employee_scope = if connection_changed || user_changed {
        crate::app::digital_employees::chat::check_scope(app, None)
    } else {
        Task::none()
    };
    #[cfg(target_arch = "wasm32")]
    let employee_scope = Task::none();
    #[cfg(not(target_arch = "wasm32"))]
    let media = if connection_changed || user_changed {
        app.chat_image_preview.close();
        #[cfg(target_os = "macos")]
        crate::app::chat_video::close(app);
        Task::batch([
            crate::app::message::chat::media_jobs::gateway_changed(app),
            super::multimodal::gateway_changed(app),
        ])
    } else {
        Task::none()
    };
    #[cfg(target_arch = "wasm32")]
    let media = Task::none();
    Task::batch([save, leave_project, preferences, sessions, employee_scope, media, Task::done(Message::GatewayHealthTick)])
}

#[cfg(test)]
#[path = "gateway_client_tests.rs"]
mod tests;
