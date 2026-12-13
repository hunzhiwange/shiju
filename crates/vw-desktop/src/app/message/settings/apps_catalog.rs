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
    Launch(crate::app::components::system_settings_apps::launch::LaunchMessage),
    Preferences(crate::app::components::system_settings_apps::preferences::PreferencesMessage),
    Lifecycle(super::apps_lifecycle::LifecycleMessage),
    HostInput(String),
    TokenInput(String),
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
