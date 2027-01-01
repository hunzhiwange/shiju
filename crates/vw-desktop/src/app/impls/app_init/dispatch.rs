use crate::app::state::RuntimePlatform;
use crate::app::{App, Message, message};
use desktop_settings_agents::acp_update::sort_acp_agent_names;
#[cfg(target_arch = "wasm32")]
use desktop_settings_network::bootstrap::selected_gateway_became_healthy;
#[cfg(not(target_arch = "wasm32"))]
use desktop_settings_network::bootstrap::selected_gateway_health_key;
#[cfg(not(target_arch = "wasm32"))]
use desktop_settings_network::startup::startup_retry_interval;
use iced::Task;

pub(in crate::app) enum Update {
    Continue(Task<Message>),
    Return(Task<Message>),
}
pub(in crate::app) fn update(app: &mut App, message: Message) -> Update {
    match message {
        #[cfg(not(target_arch = "wasm32"))]
        Message::StartupCliServiceBootstrapped(result) => Update::Continue({
            if app.startup_state == crate::app::state::NativeStartupState::Ready {
                return Update::Return(Task::none());
            }
            match result {
                Ok(()) => {
                    app.startup_state = crate::app::state::NativeStartupState::Ready;
                    tracing::info!(
                        target: "vw_desktop",
                        "desktop gateway is ready"
                    );
                }
                Err(error) => {
                    let retry_after = startup_retry_interval(app.startup_started_at.elapsed());
                    tracing::debug!(
                        target: "vw_desktop",
                        error = %error,
                        retry_after_seconds = retry_after.as_secs(),
                        "desktop CLI service bootstrap will retry"
                    );
                    return Update::Return(Task::perform(
                        async move {
                            tokio::time::sleep(retry_after).await;
                            crate::app::config::bootstrap_cli_service_async().await
                        },
                        Message::StartupCliServiceBootstrapped,
                    ));
                }
            }
            crate::app::cli_workbench::recovery::prepare_startup(app);
            let tasks = vec![
                crate::app::message::account::load_repository(),
                app.startup_configuration.load(crate::app::config::gateway_client_endpoint()).map(
                    |(generation, snapshot)| {
                        Message::StartupGatewaySnapshotLoaded(generation, snapshot)
                    },
                ),
                Task::done(Message::GatewayHealthTick),
                Task::done(Message::Settings(Box::new(message::SettingsMessage::ModelsRefresh))),
                crate::app::workbench_projects::ensure_project_catalog(app),
                crate::app::project_order::ensure_loaded(
                    app,
                    crate::app::config::gateway_client_endpoint(),
                ),
                app.load_startup_sessions(),
                app.apply_native_backdrop_to_windows(),
            ];
            Task::batch(tasks)
        }),
        #[cfg(not(target_arch = "wasm32"))]
        Message::StartupFastPathReady => Update::Continue({
            let endpoint = crate::app::config::gateway_client_endpoint();
            let snapshot = app.startup_configuration.load(endpoint.clone()).map(
                |(generation, snapshot)| {
                    Message::StartupGatewaySnapshotLoaded(generation, snapshot)
                },
            );
            let sessions = app.load_startup_sessions();
            let project_order = crate::app::project_order::ensure_loaded(app, endpoint);
            Task::batch([snapshot, sessions, project_order])
        }),
        #[cfg(not(target_arch = "wasm32"))]
        Message::StartupGatewaySnapshotLoaded(generation, snapshot) => {
            Update::Continue(app.apply_startup_gateway_snapshot(generation, *snapshot))
        }
        #[cfg(not(target_arch = "wasm32"))]
        Message::StartupSessionsLoaded(generation, message) => Update::Continue({
            let succeeded = matches!(
                &*message,
                message::ProjectMessage::SessionBootstrapLoaded { result: Ok(_), .. }
            );
            if app.startup_configuration.accept_sessions(
                generation,
                succeeded,
                &crate::app::config::gateway_client_endpoint(),
            ) && app.session_state.active_session_id.is_none()
            {
                return Update::Return(app.update(Message::Project(message)));
            }
            Task::none()
        }),
        Message::StartupAppConfigLoaded(result) | Message::BootstrapAppConfig(result) => {
            Update::Continue({
                if let Ok(cfg) = result {
                    app.apply_bootstrap_app_config(*cfg);
                }
                #[cfg(not(target_arch = "wasm32"))]
                if !app.desktop_update.initial_check_started {
                    app.desktop_update.initial_check_started = true;
                    return Update::Return(Task::batch([
                        message::view::sync_task_pet_window(app),
                        Task::done(Message::View(Box::new(
                            message::ViewMessage::AutoCheckAppUpdate,
                        ))),
                    ]));
                }
                message::view::sync_task_pet_window(app)
            })
        }
        Message::StartupSystemSettingsLoaded(result) | Message::BootstrapSystemSettings(result) => {
            Update::Continue({
                if let Ok(system) = result {
                    app.apply_bootstrap_system_settings(*system);
                    let appearance = app.sync_appearance_runtime();
                    let health = Task::done(Message::GatewayHealthTick);
                    let mut tasks = vec![
                        health,
                        Task::done(Message::Settings(Box::new(
                            crate::app::message::SettingsMessage::ModelsRefresh,
                        ))),
                    ];
                    if appearance.units() > 0 {
                        tasks.push(appearance);
                    }
                    return Update::Return(Task::batch(tasks));
                }
                Task::none()
            })
        }
        Message::StartupAgentConfigLoaded(result) => Update::Continue({
            match result {
                Ok(config) => app.apply_bootstrap_agent_config(&config),
                Err(error) => {
                    tracing::warn!(
                        target: "vw_desktop",
                        error = %error,
                        "failed to reload agent config after gateway bootstrap"
                    );
                }
            }
            Task::none()
        }),
        Message::StartupBrowserConfigLoaded(result) | Message::BootstrapBrowserConfig(result) => {
            Update::Continue({
                if let Ok(browser) = result {
                    desktop_settings_network::bootstrap::apply_bootstrap_browser_settings(
                        &mut app.browser_settings,
                        *browser,
                    );
                }
                Task::none()
            })
        }
        Message::BootstrapAcpAgentsLoaded(result) => Update::Continue({
            if let Ok(acp_agents) = result {
                app.session_state.acp_agents = sort_acp_agent_names(acp_agents);
            }
            Task::none()
        }),
        Message::BootstrapArchivedSessions(result) => Update::Continue({
            if let Ok(archived_session_ids) = result {
                app.session_state.archived_session_ids = *archived_session_ids;
            }
            Task::none()
        }),
        Message::ExternalAppsLoaded(result) => Update::Continue({
            if let Ok(state) = result {
                let state = *state;
                let platform =
                    state.platform.as_deref().and_then(RuntimePlatform::from_gateway_str);
                app.apply_external_apps_state(platform, state.apps);
            }
            Task::none()
        }),
        Message::GatewayHealthTick => Update::Continue({
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(manager) = &mut app.lsp_manager {
                manager.reap_unused();
                // A server stopped during indexing will not send its final progress event.
                let mut changed = false;
                for preview in std::iter::once(&mut app.preview_state)
                    .chain(app.main_windows.inactive_mut().map(|window| &mut window.preview_state))
                {
                    let before = preview.lsp_progress.len();
                    preview.lsp_progress.retain(|key, _| manager.has_server(key));
                    changed |= before != preview.lsp_progress.len();
                }
                if changed {
                    app.main_windows.request_all_redraws();
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            for terminal in app.terminals_by_project.values_mut().chain(
                app.main_windows
                    .inactive_mut()
                    .flat_map(|state| state.terminals_by_project.values_mut()),
            ) {
                terminal.reap_inactive();
            }
            let servers = app.gateway_client_settings.servers.clone();
            if servers.is_empty() {
                Task::none()
            } else {
                Task::perform(
                    message::gateway_health::check_servers(servers),
                    Message::GatewayHealthChecked,
                )
            }
        }),
        Message::GatewayHealthChecked(results) => Update::Continue({
            #[cfg(not(target_arch = "wasm32"))]
            let selected_gateway_is_healthy =
                selected_gateway_health_key(&app.gateway_client_settings).is_some_and(|key| {
                    results.iter().any(|(candidate, healthy)| *healthy && candidate == &key)
                });
            #[cfg(target_arch = "wasm32")]
            let selected_gateway_became_healthy =
                selected_gateway_became_healthy(&app.gateway_client_settings, &results);
            desktop_settings_network::bootstrap::apply_health_results(
                &mut app.gateway_client_settings,
                results,
            );
            #[cfg(not(target_arch = "wasm32"))]
            if app.startup_state == crate::app::state::NativeStartupState::Ready
                && selected_gateway_is_healthy
            {
                let load_sessions = app.load_startup_sessions();
                return Update::Return(Task::batch([
                    app.startup_configuration
                        .load(crate::app::config::gateway_client_endpoint())
                        .map(|(generation, snapshot)| {
                            Message::StartupGatewaySnapshotLoaded(generation, snapshot)
                        }),
                    load_sessions,
                    crate::app::cli_workbench::recovery::gateway_ready(app),
                    crate::app::project_order::ensure_loaded(
                        app,
                        crate::app::config::gateway_client_endpoint(),
                    ),
                ]));
            }
            #[cfg(target_arch = "wasm32")]
            if selected_gateway_became_healthy {
                return Update::Return(Task::batch(vec![
                    Task::perform(crate::app::config::load_full_agent_config_async(), |result| {
                        Message::StartupAgentConfigLoaded(result.map(Box::new))
                    }),
                    crate::app::message::settings::reload_agents_config_task(
                        app.agents_settings.project_path.clone(),
                    ),
                    crate::app::project_order::ensure_loaded(
                        app,
                        crate::app::config::gateway_client_endpoint(),
                    ),
                ]));
            }
            Task::none()
        }),
        _ => unreachable!("non-startup message routed to startup adapter"),
    }
}
