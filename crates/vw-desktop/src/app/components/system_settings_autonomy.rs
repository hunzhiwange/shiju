use crate::app::{App, Message};
use crate::app::message::SettingsMessage;
use desktop_settings_agents::autonomy_message::Message as Local;
use desktop_settings_agents::autonomy_inputs::View;
use iced::Element;
fn map(message: Local) -> Message { match message {
 Local::AutonomySave => Message::Settings(SettingsMessage::AutonomySave),
        Local::AutonomyBlockHighRiskCommandsToggled(a) => Message::Settings(SettingsMessage::AutonomyBlockHighRiskCommandsToggled(a)),
        Local::AutonomyHelpClose => Message::Settings(SettingsMessage::AutonomyHelpClose),
        Local::AutonomyHelpOpen => Message::Settings(SettingsMessage::AutonomyHelpOpen),
        Local::AutonomyLevelChanged(a) => Message::Settings(SettingsMessage::AutonomyLevelChanged(a)),
        Local::AutonomyListAdd(a) => Message::Settings(SettingsMessage::AutonomyListAdd(a)),
        Local::AutonomyListSuggestionsToggled(kind) => Message::Settings(SettingsMessage::AutonomyListSuggestionsToggled(kind)),
        Local::AutonomySuggestedItemAdded(kind, value) => Message::Settings(SettingsMessage::AutonomySuggestedItemAdded(kind, value)),
        Local::AutonomyListDraftChanged(a, b) => Message::Settings(SettingsMessage::AutonomyListDraftChanged(a, b)),
        Local::AutonomyListRemoveCanceled => Message::Settings(SettingsMessage::AutonomyListRemoveCanceled),
        Local::AutonomyListRemoveConfirmed(a, b) => Message::Settings(SettingsMessage::AutonomyListRemoveConfirmed(a, b)),
        Local::AutonomyListRemoveRequested(a, b) => Message::Settings(SettingsMessage::AutonomyListRemoveRequested(a, b)),
        Local::AutonomyRequireApprovalForMediumRiskToggled(a) => Message::Settings(SettingsMessage::AutonomyRequireApprovalForMediumRiskToggled(a)),
        Local::AutonomyShellRedirectPolicyChanged(a) => Message::Settings(SettingsMessage::AutonomyShellRedirectPolicyChanged(a)),
        Local::AutonomyToolQueryChanged(query) => Message::Settings(SettingsMessage::AutonomyToolQueryChanged(query)),
        Local::AutonomyToolApprovalChanged(tool, approval) => Message::Settings(SettingsMessage::AutonomyToolApprovalChanged(tool, approval)),
        Local::AutonomyTabSelected(a) => Message::Settings(SettingsMessage::AutonomyTabSelected(a)),
        Local::AutonomyWorkspaceOnlyToggled(a) => Message::Settings(SettingsMessage::AutonomyWorkspaceOnlyToggled(a)),
Local::None => Message::None, Local::CopyCode(value) => Message::CopyCode(value), Local::OpenUrlExternal(value) => Message::View(crate::app::message::ViewMessage::OpenUrlExternal(value)), Local::AppendText(value) => Message::Chat(crate::app::message::ChatMessage::AppendText(value)),
}}
fn inputs(app: &App) -> View<'_> {
    View {
        autonomy_settings: &app.autonomy_settings,
        available_tools: &app.agents_settings.available_tools,
        desktop_locale: app.general_settings.desktop_locale,
        app_theme: &app.appearance.app_theme,
        last_copied_code_hash: app.clipboard_state.last_copied_code_hash,
        help_text: |i18n, theme, title, body| {
            crate::app::components::chat_panel::message_view::selectable_titled_text(
                title,
                body,
                theme.map(|theme| theme.palette().text),
                i18n,
            )
            .map(|message| match message {
                Message::CopyCode(text) => Local::CopyCode(text),
                Message::View(crate::app::message::ViewMessage::OpenUrlExternal(url)) => {
                    Local::OpenUrlExternal(url)
                }
                Message::Chat(crate::app::message::ChatMessage::AppendText(text)) => {
                    Local::AppendText(text)
                }
                _ => Local::None,
            })
        },
    }
}
pub(super) fn tab_buttons(app: &App) -> impl Iterator<Item = Element<'_, Message>> {
    desktop_settings_agents::system_settings_autonomy::tab_buttons(
        &inputs(app),
        app.navigation_panels.security_autonomy_active,
    )
    .into_iter()
    .map(|button| button.map(map))
}

pub(super) fn command_settings(app: &App) -> Element<'_, Message> {
    desktop_settings_agents::system_settings_autonomy::command_settings(&inputs(app)).map(map)
}

pub(super) fn content(app: &App) -> impl Iterator<Item = Element<'_, Message>> {
    desktop_settings_agents::system_settings_autonomy::content(&inputs(app)).into_iter().map(|row| row.map(map))
}
pub(crate) use desktop_settings_agents::system_settings_autonomy::AUTONOMY_TABS;
pub fn view_overlays<'a>(app: &'a App, dialog: Element<'a, Message>) -> Element<'a, Message> { desktop_settings_agents::system_settings_autonomy::view_overlays(&inputs(app), dialog, map) }
#[cfg(test)]
#[path = "system_settings_autonomy_tests.rs"]
mod system_settings_autonomy_tests;

#[cfg(test)]
#[path = "system_settings_autonomy_ui_refresh_22_tests.rs"]
mod ui_refresh_22_tests;

#[cfg(test)] use crate::app::state::{AutonomyListKind, AutonomySettingsTab};

#[cfg(test)]
#[path = "settings_help_routing_tests.rs"]
mod routing_tests;
