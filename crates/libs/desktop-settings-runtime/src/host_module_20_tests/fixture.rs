pub use crate::Message;
use crate::state::HooksSettingsState;
pub use iced::{Element, Length, widget::container};

pub struct Fixture {
    pub hooks_settings: HooksSettingsState,
    pub desktop_locale: config_ui::DesktopLocale,
    pub app_theme: iced::Theme,
}
impl desktop_chat_view::message_view::markdown_selection::SelectionMessage for Message {
    fn none() -> Self {
        Self::None
    }
    fn copy(text: String) -> Self {
        Self::CopyCode(text)
    }
    fn context(effect: desktop_ui_controls::text_editor_context_menu::TextContextEffect) -> Self {
        match effect {
            desktop_ui_controls::text_editor_context_menu::TextContextEffect::Copy(text) => {
                Self::CopyCode(text)
            }
            _ => Self::None,
        }
    }
    fn selection(_: String, _: usize, _: usize, _: Option<String>) -> Self {
        Self::None
    }
}
fn help<'a>(
    title: &'a str,
    body: std::borrow::Cow<'a, str>,
    color: Option<iced::Color>,
    i18n: desktop_i18n::I18n,
) -> Element<'a, Message> {
    desktop_chat_view::message_view::markdown_selection::selectable_titled_text(
        title, body, color, i18n,
    )
}
pub mod hooks {
    use super::*;
    pub fn view(app: &Fixture) -> Element<'_, Message> {
        crate::system_settings_hooks::view(crate::system_settings_hooks::View {
            hooks_settings: &app.hooks_settings,
            desktop_locale: app.desktop_locale,
            app_theme: &app.app_theme,
            can_open_log_directory: false,
            render_help: help,
        })
    }
}
impl Default for Fixture { fn default() -> Self { Self { hooks_settings: Default::default(), desktop_locale: Default::default(), app_theme: iced::Theme::Light } } }
