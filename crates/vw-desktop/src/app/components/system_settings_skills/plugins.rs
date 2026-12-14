use crate::app::{App, Message};
use desktop_settings_skills::plugins::{self, ViewState};

pub(crate) fn view(app: &App) -> iced::Element<'_, Message> {
    plugins::view(view_state(app)).map(super::browser::message)
}

pub(crate) fn embedded_view(app: &App) -> iced::Element<'_, Message> {
    plugins::embedded_view(view_state(app)).map(super::browser::message)
}

fn view_state(app: &App) -> ViewState<'_> {
    let s = &app.skills_settings;
    ViewState {
        desktop_locale: app.general_settings.desktop_locale,
        app_theme: &app.appearance.app_theme,
        query: &s.query,
        plugin_catalog: &s.plugin_catalog,
        selected_plugin_id: &s.selected_plugin_id,
        plugin_loading: s.plugin_loading,
        can_open_folder: cfg!(not(target_arch = "wasm32"))
            && crate::app::config::gateway_client_endpoint().is_loopback(),
        plugin_status_message: &s.plugin_status_message,
        plugin_status_message_translation: &s.plugin_status_message_translation,
        plugin_status_is_error: s.plugin_status_is_error,
    }
}
