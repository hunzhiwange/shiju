pub mod editor;
pub mod gallery;
pub mod preview;

use crate::app::message::settings::SettingsMessage;
use crate::app::{App, Message};
use iced::Element;

pub fn view(app: &App) -> Element<'_, Message> {
    gallery::view(app)
}

pub(super) fn embedded_view(app: &App) -> Element<'_, Message> {
    desktop_settings_appearance::system_settings_themes::gallery::embedded_view(&inputs(app))
}

pub(super) fn editor_overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    desktop_settings_appearance::system_settings_themes::editor_overlay(&inputs(app), base)
}

fn inputs(app: &App) -> desktop_settings_appearance::system_settings_themes::View<'_, Message> {
    desktop_settings_appearance::system_settings_themes::View {
        desktop_locale: app.general_settings.desktop_locale, app_theme: &app.appearance.app_theme,
        color_scheme: app.appearance.selected_scheme(),
        active_custom_theme_id: &app.appearance.active_custom_theme_id,
        themes_settings: &app.themes_settings,
        map: |message| Message::Settings(Box::new(SettingsMessage::Themes(message))),
        none: Message::None,
        help: |title, body, color, i18n| super::chat_panel::message_view::selectable_titled_text(title, body, color, i18n),
    }
}
