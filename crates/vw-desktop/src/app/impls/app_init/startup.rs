use iced::Task;

use super::*;

pub(super) fn build_startup_task(app: &mut App) -> Task<Message> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let selected_server = app
            .gateway_client_settings
            .servers
            .iter()
            .find(|server| server.id == app.gateway_client_settings.selected_server_id)
            .cloned();
        let fast_probe = match selected_server {
            Some(server) => Task::perform(
                crate::app::message::gateway_health::check_servers(vec![server]),
                |results| {
                    if results.iter().any(|(_, healthy)| *healthy) {
                        Message::StartupFastPathReady
                    } else {
                        Message::None
                    }
                },
            ),
            None => Task::none(),
        };
        Task::batch([
            Task::perform(
                crate::app::config::bootstrap_cli_service_async(),
                Message::StartupCliServiceBootstrapped,
            ),
            crate::app::message::account::load_repository(),
            fast_probe,
        ])
    }

    #[cfg(target_arch = "wasm32")]
    {
        Task::batch(vec![
            crate::app::message::account::load_repository(),
            Task::done(Message::GatewayHealthTick),
            crate::app::config::load_scoped_desktop_preferences(crate::app::config::gateway_client_endpoint()),
            crate::app::project_order::ensure_loaded(app, crate::app::config::gateway_client_endpoint()),
            Task::perform(
                crate::app::config::load_system_settings_config_async(),
                |result| Message::BootstrapSystemSettings(result.map(Box::new)),
            ),
            Task::perform(
                crate::app::config::load_browser_config_async(),
                |result| Message::BootstrapBrowserConfig(result.map(Box::new)),
            ),
            Task::perform(
                async {
                    crate::app::config::load_enabled_acp_config_async()
                        .await
                        .map(|cfg| sort_acp_agents(&cfg))
                },
                Message::BootstrapAcpAgentsLoaded,
            ),
            Task::perform(
                async move {
                    desktop_session::session_gateway::gateway_load_archived_session_ids_async(
                        crate::app::config::gateway_client_endpoint(),
                        None,
                    )
                    .await
                },
                |result| Message::BootstrapArchivedSessions(result.map(Box::new)),
            ),
            Task::perform(
                crate::app::message::project::helpers::load_gateway_recent_projects(),
                |result| {
                    Message::Project(Box::new(
                        crate::app::message::ProjectMessage::RecentProjectsLoaded(result),
                    ))
                },
            ),
            Task::perform(
                async move {
                    desktop_session::session_gateway::gateway_external_apps_async(
                        crate::app::config::gateway_client_endpoint(),
                    )
                    .await
                },
                |result| Message::ExternalAppsLoaded(result.map(Box::new)),
            ),
            app.reload_sessions_for_project(None),
        ])
    }
}
#[cfg(test)]
#[path = "startup_tests.rs"]
mod startup_tests;

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) use desktop_settings_network::startup::StartupConfiguration;
#[cfg(not(target_arch = "wasm32"))]
pub use desktop_settings_network::startup::StartupGatewaySnapshot;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;

    impl App {
        pub(crate) fn note_startup_setting_edit(&mut self, field: &'static str) {
            let scope = config::preferences_scope(&config::gateway_client_endpoint());
            self.startup_configuration.note_startup_setting_edit(scope, field);
        }

        pub(crate) fn note_startup_worktree_edit(&mut self, path: &str) {
            let scope = config::preferences_scope(&config::gateway_client_endpoint());
            self.startup_configuration.note_startup_worktree_edit(scope, path);
        }

        pub(crate) fn merge_startup_worktree_settings(
            &mut self,
            mut snapshot: HashMap<String, bool>,
        ) {
            let scope = config::preferences_scope(&config::gateway_client_endpoint());
            self.startup_configuration.merge_worktrees(
                &scope,
                &mut snapshot,
                &self.workspace_state.project_worktree_enabled,
            );
            if !self.project_editor.project_edit_worktree_dirty
                && let Some(path) = self.project_editor.project_edit_path.as_ref()
            {
                self.project_editor.project_edit_worktree_enabled =
                    snapshot.get(path).copied().unwrap_or(false);
            }
            self.workspace_state.project_worktree_enabled = snapshot;
        }
    }
}
