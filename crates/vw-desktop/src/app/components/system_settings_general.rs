use crate::app::{App, Message, Shell, TerminalTheme, message};
use desktop_settings_appearance::general as domain;
pub(super) use domain::GENERAL_TABS;
use iced::Element;
fn inputs(app: &App) -> domain::View<'_, Shell> {
    domain::View {
        desktop_locale: app.general_settings.desktop_locale,
        app_theme: &app.appearance.app_theme,
        shell: app.terminal.shell,
        shell_options: Shell::all(),
        font_family: &app.terminal.font_family,
        displayed_font_size: app
            .terminal_config_persistence
            .displayed_font_size(app.terminal.font_size),
        chat_timezone: &app.general_settings.chat_timezone,
        launch_at_login: app.lifecycle.launch_at_login,
        launch_at_login_busy: app.lifecycle.launch_at_login_busy,
        shiju_cloud_saving: app.general_settings.shiju_cloud_saving,
        close_to_tray: app.lifecycle.close_to_tray,
        task_completion_notification: app.general_settings.task_completion_notification,
        notification_supported: crate::app::desktop_notification::SUPPORTED,
        visual_quality_mode: app.appearance.visual_quality_mode,
        window_backdrop_mode: app.appearance.window_backdrop_mode,
        ambient_glow_enabled: app.appearance.ambient_glow_enabled,
        native_backdrop_supported: desktop_platform::window_backdrop::supports_native_backdrop(),
        general_settings_tab: app.general_settings.general_settings_tab,
    }
}
pub fn view(app: &App) -> Element<'_, Message> {
    use crate::app::state::GeneralSettingsTab;
    let subpage = match app.general_settings.general_settings_tab {
        GeneralSettingsTab::Editor => super::system_settings_editor::content(app),
        GeneralSettingsTab::Companion => super::system_settings_companion::content(app),
        GeneralSettingsTab::Themes => super::system_settings_themes::embedded_view(app),
        _ => iced::widget::Space::new().into(),
    };
    domain::view(&inputs(app), map_message, render_help, subpage)
}
fn map_message(action: domain::Action<Shell>) -> Message {
    use domain::Action as A;
    match action {
        A::ShellSelected(v) => Message::Terminal(Box::new(message::TerminalMessage::ShellSelected(v))),
        A::TerminalSystemTheme => {
            Message::Terminal(Box::new(message::TerminalMessage::ThemeSelected(TerminalTheme::System)))
        }
        A::FontSelected(v) => Message::Terminal(Box::new(message::TerminalMessage::FontSelected(v))),
        A::FontSizePreview(v) => Message::Terminal(Box::new(message::TerminalMessage::FontSizePreview(v))),
        A::FontSizePreviewCommit => {
            Message::Terminal(Box::new(message::TerminalMessage::FontSizePreviewCommit))
        }
        A::LocaleSelected(v) => Message::Settings(Box::new(message::SettingsMessage::General(
            message::GeneralSettingsMessage::LocaleSelected(v),
        ))),
        A::TimezoneSelected(v) => Message::Settings(Box::new(message::SettingsMessage::General(
            message::GeneralSettingsMessage::TimezoneSelected(v),
        ))),
        A::LaunchAtLoginToggled(v) => Message::Settings(Box::new(message::SettingsMessage::General(
            message::GeneralSettingsMessage::LaunchAtLoginToggled(v),
        ))),
        A::ShijuCloudToggled(v) => Message::Settings(Box::new(message::SettingsMessage::General(
            message::GeneralSettingsMessage::ShijuCloudToggled(v),
        ))),
        A::CloseToTrayToggled(v) => Message::Settings(Box::new(message::SettingsMessage::General(
            message::GeneralSettingsMessage::CloseToTrayToggled(v),
        ))),
        A::TaskCompletionNotificationToggled(v) => {
            Message::Settings(Box::new(message::SettingsMessage::General(
                message::GeneralSettingsMessage::TaskCompletionNotificationToggled(v),
            )))
        }
        A::TestTaskCompletionNotification => Message::Settings(Box::new(message::SettingsMessage::General(
            message::GeneralSettingsMessage::TestTaskCompletionNotification,
        ))),
        A::VisualQualityModeSelected(v) => Message::Settings(Box::new(message::SettingsMessage::General(
            message::GeneralSettingsMessage::VisualQualityModeSelected(v),
        ))),
        A::WindowBackdropModeSelected(v) => Message::Settings(Box::new(message::SettingsMessage::General(
            message::GeneralSettingsMessage::WindowBackdropModeSelected(v),
        ))),
        A::AmbientGlowToggled(v) => Message::Settings(Box::new(message::SettingsMessage::General(
            message::GeneralSettingsMessage::AmbientGlowToggled(v),
        ))),
        A::TabSelected(v) => Message::Settings(Box::new(message::SettingsMessage::General(
            message::GeneralSettingsMessage::TabSelected(v),
        ))),
    }
}
fn render_help<'a>(
    title: &'a str,
    body: std::borrow::Cow<'a, str>,
    color: Option<iced::Color>,
    i18n: desktop_i18n::I18n,
) -> iced::Element<'a, Message> {
    super::chat_panel::message_view::selectable_titled_text(title, body, color, i18n)
}
#[cfg(test)]
mod test_adapters {
    use super::*;
    pub(super) fn terminal_shell_selected(shell: Shell) -> Message {
        map_message(domain::Action::ShellSelected(shell))
    }

    pub(super) fn terminal_theme_selected(theme: TerminalTheme) -> Message {
        match theme {
            TerminalTheme::System => map_message(domain::Action::TerminalSystemTheme),
        }
    }

    pub(super) fn terminal_font_selected(font_family: String) -> Message {
        map_message(domain::Action::FontSelected(font_family))
    }

    pub(super) fn timezone_selected(timezone: String) -> Message {
        map_message(domain::Action::TimezoneSelected(timezone))
    }

    pub(super) fn terminal_font_size_changed(font_size: f32) -> Message {
        map_message(domain::Action::FontSizePreview(font_size))
    }
}
#[cfg(test)]
use test_adapters::*;
#[cfg(test)]
#[path = "system_settings_general_tests.rs"]
mod system_settings_general_tests;
