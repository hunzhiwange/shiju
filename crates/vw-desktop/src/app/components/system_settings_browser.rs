use crate::app::{App, Message};
use crate::app::message::settings::SettingsMessage;
use iced::Element;
use desktop_settings_network::system_settings_browser as domain;

fn inputs(app: &App) -> domain::View<'_> {
    domain::View {
        browser_settings: &app.browser_settings,
        desktop_locale: app.general_settings.desktop_locale,
        app_theme: &app.appearance.app_theme,
        render_help: super::system_settings_browser::render_help,
    }
}
pub fn view(app: &App) -> Element<'_, Message> {
    domain::view(inputs(app)).map(super::system_settings_browser::map_message)
}
#[cfg(test)]
pub(super) fn content(app: &App) -> Element<'_, Message> {
    domain::content(inputs(app)).map(map_message)
}
pub(super) fn map_message(message: desktop_settings_network::Message) -> Message {
    use desktop_settings_network::Message as Local;
    match message {
        Local::HttpRequest(message) => Message::Settings(Box::new(SettingsMessage::HttpRequest(message))),
        Local::WebSearch(message) => Message::Settings(Box::new(SettingsMessage::WebSearch(message))),
        Local::Tunnel(message) => Message::Settings(Box::new(SettingsMessage::Tunnel(message))),
        Local::ProxyEnabledToggled(value) => Message::Settings(Box::new(SettingsMessage::ProxyEnabledToggled(value))),
        Local::ProxyScopeTextChanged(value) => Message::Settings(Box::new(SettingsMessage::ProxyScopeTextChanged(value))),
        Local::ProxyHttpChanged(value) => Message::Settings(Box::new(SettingsMessage::ProxyHttpChanged(value))),
        Local::ProxyHttpsChanged(value) => Message::Settings(Box::new(SettingsMessage::ProxyHttpsChanged(value))),
        Local::ProxyAllChanged(value) => Message::Settings(Box::new(SettingsMessage::ProxyAllChanged(value))),
        Local::ProxyNoProxyChanged(value) => Message::Settings(Box::new(SettingsMessage::ProxyNoProxyChanged(value))),
        Local::ProxyNoProxyEdited(value) => Message::Settings(Box::new(SettingsMessage::ProxyNoProxyEdited(value))),
        Local::ProxyServicesChanged(value) => Message::Settings(Box::new(SettingsMessage::ProxyServicesChanged(value))),
        Local::ProxyServicesEdited(value) => Message::Settings(Box::new(SettingsMessage::ProxyServicesEdited(value))),
        Local::ProxyHelpOpen => Message::Settings(Box::new(SettingsMessage::ProxyHelpOpen)),
        Local::ProxyHelpClose => Message::Settings(Box::new(SettingsMessage::ProxyHelpClose)),
        Local::NetworkTabSelected(tab) => {
            Message::Settings(Box::new(SettingsMessage::SystemTabSelected(super::system_settings_network::system_tab(tab))))
        }
        Local::NetworkHelpOpen(tab) => {
            Message::Settings(Box::new(SettingsMessage::SystemHelpOpen(super::system_settings_network::system_tab(tab))))
        }
        Local::None => Message::None,
        Local::Browser(message) => Message::Settings(Box::new(SettingsMessage::Browser(message))),
        Local::Gateway(message) => Message::Settings(Box::new(SettingsMessage::Gateway(message))),
        Local::GatewayClient(message) => Message::Settings(Box::new(SettingsMessage::GatewayClient(message))),
        Local::BrowserHelp => Message::Settings(Box::new(SettingsMessage::SystemHelpOpen(super::system_settings::SystemTab::Browser))),
        Local::GatewayHealthTick => Message::GatewayHealthTick,
        Local::CopyCode(text) => Message::CopyCode(text),
    }
}
pub(super) fn render_help<'a>(title: &'a str, description: std::borrow::Cow<'a, str>, color: Option<iced::Color>, i18n: desktop_i18n::I18n) -> Element<'a, desktop_settings_network::Message> {
    super::chat_panel::message_view::selectable_titled_text(title, description, color, i18n)
        .map(|message| match message {
            Message::None => desktop_settings_network::Message::None,
            Message::CopyCode(text) => desktop_settings_network::Message::CopyCode(text),
            _ => unreachable!("plain help selection published a chat-only message"),
        })
}
