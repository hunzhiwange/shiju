use crate::app::{App, Message};
use iced::Task;

#[derive(Clone)]
pub enum AppsCatalogMessage {
    NativeCli(crate::app::components::system_settings_acp::cli::Event),
    SelectAcp(String),
    ManageAcp(String),
    RefreshAcp,
    Navigate(desktop_ui_controls::settings_navigation::ThirdPartyPage),
    ExternalSessions(crate::app::components::external_sessions::Event),
}
impl std::fmt::Debug for AppsCatalogMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AppsCatalogMessage")
    }
}
pub(in crate::app) fn update(app: &mut App, message: AppsCatalogMessage) -> Task<Message> {
    match message {
        AppsCatalogMessage::NativeCli(event) => {
            crate::app::components::system_settings_acp::cli::update(app, event)
        }
        AppsCatalogMessage::SelectAcp(key) => {
            app.apps_catalog.selected_acp = Some(key);
            crate::app::components::third_party_settings::navigate(
                app, desktop_ui_controls::settings_navigation::ThirdPartyPage::Agents,
            )
        }
        AppsCatalogMessage::ManageAcp(key) => {
            app.acp_settings.focus_agent(key);
            crate::app::message::view::update(app, crate::app::message::ViewMessage::OpenAcpSettings)
        }
        AppsCatalogMessage::RefreshAcp => crate::app::components::third_party_settings::refresh(app),
        AppsCatalogMessage::Navigate(page) => crate::app::components::third_party_settings::navigate(app, page),
        AppsCatalogMessage::ExternalSessions(event) => crate::app::components::external_sessions::update(app, event),
    }
}
