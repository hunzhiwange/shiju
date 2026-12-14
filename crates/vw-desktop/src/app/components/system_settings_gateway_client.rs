use crate::app::{App, Message};
use iced::Element;
use desktop_settings_network::system_settings_gateway_client as domain;

fn inputs(app: &App) -> domain::View<'_> {
    domain::View {
        gateway_client_settings: &app.gateway_client_settings,
        desktop_locale: app.general_settings.desktop_locale,
        app_theme: &app.appearance.app_theme,
        last_copied_code_hash: app.clipboard_state.last_copied_code_hash,
        render_help: super::system_settings_browser::render_help,
    }
}
#[cfg(test)]
pub fn view(app: &App) -> Element<'_, Message> {
    domain::view(inputs(app)).map(super::system_settings_browser::map_message)
}
pub fn with_manager<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    domain::with_manager(inputs(app), base, super::system_settings_browser::map_message)
}
