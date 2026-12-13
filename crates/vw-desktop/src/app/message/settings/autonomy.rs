use crate::app::{App, Message};
use super::SettingsMessage;
use iced::Task;
use desktop_settings_agents::{autonomy_message::Message as Local, autonomy_update};
pub fn update(app: &mut App, message: SettingsMessage) -> Task<Message> {
 let message = match message {
SettingsMessage::AutonomyBlockHighRiskCommandsToggled(v0) => Local::AutonomyBlockHighRiskCommandsToggled(v0),
SettingsMessage::AutonomyHelpClose => Local::AutonomyHelpClose,
SettingsMessage::AutonomyHelpOpen => Local::AutonomyHelpOpen,
SettingsMessage::AutonomyLevelChanged(v0) => Local::AutonomyLevelChanged(v0),
SettingsMessage::AutonomyListAdd(v0) => Local::AutonomyListAdd(v0),
SettingsMessage::AutonomyListSuggestionsToggled(kind) => Local::AutonomyListSuggestionsToggled(kind),
SettingsMessage::AutonomySuggestedItemAdded(kind, value) => Local::AutonomySuggestedItemAdded(kind, value),
SettingsMessage::AutonomyListDraftChanged(v0, v1) => Local::AutonomyListDraftChanged(v0, v1),
SettingsMessage::AutonomyListRemoveCanceled => Local::AutonomyListRemoveCanceled,
SettingsMessage::AutonomyListRemoveConfirmed(v0, v1) => Local::AutonomyListRemoveConfirmed(v0, v1),
SettingsMessage::AutonomyListRemoveRequested(v0, v1) => Local::AutonomyListRemoveRequested(v0, v1),
SettingsMessage::AutonomyRequireApprovalForMediumRiskToggled(v0) => Local::AutonomyRequireApprovalForMediumRiskToggled(v0),
SettingsMessage::AutonomyShellRedirectPolicyChanged(v0) => Local::AutonomyShellRedirectPolicyChanged(v0),
SettingsMessage::AutonomyToolQueryChanged(query) => Local::AutonomyToolQueryChanged(query),
        SettingsMessage::AutonomyToolApprovalChanged(tool, approval) => Local::AutonomyToolApprovalChanged(tool, approval),
        SettingsMessage::AutonomyTabSelected(tab) => {
    app.navigation_panels.security_autonomy_active = true;
    Local::AutonomyTabSelected(tab)
}
SettingsMessage::AutonomyWorkspaceOnlyToggled(v0) => Local::AutonomyWorkspaceOnlyToggled(v0),
 SettingsMessage::AutonomySave => Local::AutonomySave,
 _ => return Task::none(),
 };
 if autonomy_update::update(&mut app.autonomy_settings, message) { persist(app) } else { Task::none() }
}
fn persist(app: &mut App) -> Task<Message> {
    if app.autonomy_save_in_flight {
        app.autonomy_save_pending = true;
        return Task::none();
    }
    app.autonomy_save_in_flight = true;
    let settings = app.autonomy_settings.clone();
    crate::app::update_autonomy_config_async(move |config| {
        autonomy_update::apply_autonomy_settings_to_config(&settings, config)
    })
}

pub(super) fn handle_saved(app: &mut App, result: Result<(), String>) -> Task<Message> {
    app.autonomy_save_in_flight = false;
    if std::mem::take(&mut app.autonomy_save_pending) {
        return persist(app);
    }
    let save_error = result.err().as_ref().map(super::server_config_unreachable_error);
    desktop_settings_security::save_feedback::autonomy_saved(&mut app.autonomy_settings, save_error);
    Task::none()
}
