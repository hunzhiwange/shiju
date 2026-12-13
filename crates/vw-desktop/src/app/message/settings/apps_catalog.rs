use super::SettingsMessage;
use crate::app::{App, Message, state::AgentAppsContext};
use iced::Task;

#[derive(Clone)]
pub enum AppsCatalogMessage {
    NativeCli(crate::app::components::system_settings_acp::cli::Event),
    SelectAcp(String),
    ManageAcp(String),
    RefreshAcp,
    Navigate(desktop_ui_controls::settings_navigation::ThirdPartyPage),
    ExternalSessions(crate::app::components::external_sessions::Event),
    ProjectProfiles(crate::app::message::project_profiles::Event),
    WorkspaceFiles(crate::app::components::workspace_files::Event),
    DailyMemory(crate::app::components::daily_memory::Event),
    HermesMemory(crate::app::components::hermes_memory::Event),
    OpenClawCatalog(crate::app::components::openclaw_catalog::Event),
    OpenClawTools(crate::app::components::openclaw_tools::Event),
    OpenClawEnv(crate::app::components::openclaw_env::Event),
    OpenClawModel(crate::app::components::openclaw_model::Event),
    OpenClawDefaults(crate::app::components::openclaw_defaults::Event),
    HermesDashboard(crate::app::components::hermes_dashboard::Event),
    Launch(crate::app::components::system_settings_apps::launch::LaunchMessage),
    Preferences(crate::app::components::system_settings_apps::preferences::PreferencesMessage),
    Lifecycle(super::apps_lifecycle::LifecycleMessage),
    HostInput(String),
    TokenInput(String),
    RefreshObservation(vw_api_app_identity::AppId),
    ObservationLoaded {
        context: AgentAppsContext,
        host: String,
        generation: u64,
        id: vw_api_app_identity::AppId,
        result: Result<vw_api_app_identity::AppReadResponse, gateway_http::AgentAppsReadError>,
    },
}
impl std::fmt::Debug for AppsCatalogMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AppsCatalogMessage")
    }
}
pub(in crate::app) fn update(app: &mut App, message: AppsCatalogMessage) -> Task<Message> {
    match message {
        AppsCatalogMessage::NativeCli(event) => {
            return crate::app::components::system_settings_acp::cli::update(app, event);
        }
        AppsCatalogMessage::SelectAcp(key) => {
            app.apps_catalog.selected_acp = Some(key);
            return crate::app::components::third_party_settings::navigate(
                app, desktop_ui_controls::settings_navigation::ThirdPartyPage::Agents,
            );
        }
        AppsCatalogMessage::ManageAcp(key) => {
            app.acp_settings.focus_agent(key);
            return crate::app::message::view::update(app, crate::app::message::ViewMessage::OpenAcpSettings);
        }
        AppsCatalogMessage::RefreshAcp => return crate::app::components::third_party_settings::refresh(app),
        AppsCatalogMessage::Navigate(page) => return crate::app::components::third_party_settings::navigate(app, page),
        AppsCatalogMessage::ExternalSessions(event) => return crate::app::components::external_sessions::update(app, event),
        AppsCatalogMessage::OpenClawCatalog(event) => return crate::app::components::openclaw_catalog::update(app, event),
        AppsCatalogMessage::OpenClawTools(event) => return crate::app::components::openclaw_tools::update(app, event),
        AppsCatalogMessage::OpenClawEnv(event) => return crate::app::components::openclaw_env::update(app, event),
        AppsCatalogMessage::OpenClawModel(event) => return crate::app::components::openclaw_model::update(app, event),
        AppsCatalogMessage::OpenClawDefaults(event) => return crate::app::components::openclaw_defaults::update(app, event),
        AppsCatalogMessage::WorkspaceFiles(event) => return crate::app::components::workspace_files::update(app, event),
        AppsCatalogMessage::DailyMemory(event) => return crate::app::components::daily_memory::update(app, event),
        AppsCatalogMessage::HermesMemory(event) => return crate::app::components::hermes_memory::update(app, event),
        AppsCatalogMessage::HermesDashboard(event) => return crate::app::components::hermes_dashboard::update(app, event),
        AppsCatalogMessage::ProjectProfiles(event) => return crate::app::message::project_profiles::update(app, event),
        AppsCatalogMessage::RefreshObservation(id) => {
            if app.apps_catalog.loading { return Task::none(); }
            let client = match crate::app::config::gateway_client() {
                Ok(client) => client,
                Err(_) => return app.show_localized_toast(crate::app::state::ToastKind::Error, "网关不可用，请重新连接", vec![]),
            };
            let context = AgentAppsContext {
                gateway: client.endpoint().base_url(),
                tenant: client.endpoint().tenant_scope().clone(),
                project: app.navigation_tabs.project_path.clone(),
            };
            let request = match catalog_input(&mut app.apps_catalog).begin_observation(&context, id) {
                Ok(Some(request)) => request,
                Ok(None) => return Task::none(),
                Err(error) => return app.show_error_toast(error),
            };
            let desktop_settings_apps::system_settings_apps::catalog_update::ObservationRequest { generation, host, token } = request;
            return Task::perform(async move {
                let client = gateway_app_read::GatewayAppReadClient::new(client.transport().clone());
                let result = client.agent_apps_installations_authorized(&host, id, &token).await;
                Message::Settings(SettingsMessage::AppsCatalog(AppsCatalogMessage::ObservationLoaded {
                    context, host, generation, id, result,
                }))
            }, |message| message);
        }
        AppsCatalogMessage::ObservationLoaded { context, host, generation, id, result } => {
            let current = crate::app::config::gateway_client().ok().map(|client| AgentAppsContext {
                gateway: client.endpoint().base_url(),
                tenant: client.endpoint().tenant_scope().clone(),
                project: app.navigation_tabs.project_path.clone(),
            });
            let state = &mut app.apps_catalog;
            let (accepted, error) = desktop_settings_apps::system_settings_apps::catalog_update::finish_observation(
                desktop_settings_apps::system_settings_apps::catalog_update::ObservationInput {
                    context: &state.context, host: &state.host, generation: state.generation,
                    loading: &mut state.loading, rows: &mut state.rows,
                }, current.as_ref(), context, host, generation, id, result,
            );
            if accepted { state.loaded_at = None; }
            return error.map(|error| app.show_error_toast(error)).unwrap_or_else(Task::none);
        }
        AppsCatalogMessage::Launch(message) => {
            return crate::app::components::system_settings_apps::launch::update(app, message);
        }
        AppsCatalogMessage::Preferences(message) => {
            return crate::app::components::system_settings_apps::preferences::update(app, message);
        }
        AppsCatalogMessage::Lifecycle(message) => {
            return super::apps_lifecycle::update(app, message);
        }
        AppsCatalogMessage::HostInput(host) => {
            crate::app::components::third_party_settings::invalidate(app);
            app.apps_catalog.external_sessions.invalidate();
            app.app_providers.model_catalog = None;
            app.apps_catalog.hermes_dashboard.invalidate();
            app.apps_catalog.openclaw_catalog.invalidate();
            app.apps_catalog.openclaw_model.invalidate();
            app.apps_catalog.openclaw_tools.invalidate();
            app.apps_catalog.openclaw_env.invalidate();
            app.apps_catalog.openclaw_defaults.invalidate();
            app.apps_catalog.workspace_files.invalidate();
            app.apps_catalog.daily_memory.invalidate();
            app.apps_catalog.hermes_memory.invalidate();
            app.apps_catalog.project_profiles.invalidate();
            app.apps_catalog.model_diagnostics.invalidate_access();
            catalog_input(&mut app.apps_catalog).credentials(Some(host), None);
        }
        AppsCatalogMessage::TokenInput(token) => {
            crate::app::components::third_party_settings::invalidate(app);
            app.apps_catalog.external_sessions.invalidate();
            app.app_providers.model_catalog = None;
            app.apps_catalog.context =
                crate::app::config::gateway_client().ok().map(|client| AgentAppsContext {
                    gateway: client.endpoint().base_url(),
                    tenant: client.endpoint().tenant_scope().clone(),
                    project: app.navigation_tabs.project_path.clone(),
                });
            app.apps_catalog.hermes_dashboard.invalidate();
            app.apps_catalog.openclaw_catalog.invalidate();
            app.apps_catalog.openclaw_model.invalidate();
            app.apps_catalog.openclaw_tools.invalidate();
            app.apps_catalog.openclaw_env.invalidate();
            app.apps_catalog.openclaw_defaults.invalidate();
            app.apps_catalog.workspace_files.invalidate();
            app.apps_catalog.daily_memory.invalidate();
            app.apps_catalog.hermes_memory.invalidate();
            app.apps_catalog.project_profiles.invalidate();
            app.apps_catalog.model_diagnostics.invalidate_access();
            catalog_input(&mut app.apps_catalog).credentials(None, Some(token));
        }
    }
    Task::none()
}

pub(crate) fn catalog_input(state: &mut crate::app::state::AppsCatalogState) -> desktop_settings_apps::system_settings_apps::catalog_update::CatalogInput<'_> {
    desktop_settings_apps::system_settings_apps::catalog_update::CatalogInput {
        context: &mut state.context,
        host: &mut state.host, token: &mut state.token,
        generation: &mut state.generation, loading: &mut state.loading, rows: &mut state.rows,
        loaded_at: &mut state.loaded_at, error: &mut state.error, expanded: &mut state.expanded,
        lifecycle: &mut state.lifecycle,
        preferences: &mut state.preferences, launch: &mut state.launch,
    }
}
