use crate::app::{App, Message};
use crate::app::message::SettingsMessage;
use desktop_settings_security::{SecurityView, security_message::Message as Local};
use iced::Element;
pub(crate) use desktop_settings_security::system_settings_security::SECURITY_TABS;
fn map(message: Local) -> Message {
    match message {
        Local::SecurityBashSecurityEnabledToggled(a) => Message::Settings(Box::new(SettingsMessage::SecurityBashSecurityEnabledToggled(a))),
        Local::SecurityBashPolicyCheckToggled(a, b) => Message::Settings(Box::new(SettingsMessage::SecurityBashPolicyCheckToggled(a, b))),
        Local::SecurityBashValidatorCheckToggled(a, b) => Message::Settings(Box::new(SettingsMessage::SecurityBashValidatorCheckToggled(a, b))),
        Local::SecurityPolicyExpanded(expanded) => Message::Settings(Box::new(SettingsMessage::SecurityPolicyExpanded(expanded))),
        Local::SecurityValidatorsExpanded(expanded) => Message::Settings(Box::new(SettingsMessage::SecurityValidatorsExpanded(expanded))),
        Local::SecurityTabSelected(a) => Message::Settings(Box::new(SettingsMessage::SecurityTabSelected(a))),
        Local::SecurityListDraftChanged(a, b) => Message::Settings(Box::new(SettingsMessage::SecurityListDraftChanged(a, b))),
        Local::SecurityListAdd(a) => Message::Settings(Box::new(SettingsMessage::SecurityListAdd(a))),
        Local::SecurityListRemoveRequested(a, b) => Message::Settings(Box::new(SettingsMessage::SecurityListRemoveRequested(a, b))),
        Local::SecurityListRemoveConfirmed(a, b) => Message::Settings(Box::new(SettingsMessage::SecurityListRemoveConfirmed(a, b))),
        Local::SecurityListRemoveCanceled => Message::Settings(Box::new(SettingsMessage::SecurityListRemoveCanceled)),
        Local::DockerImageChanged(v) => Message::Settings(Box::new(SettingsMessage::SecurityDockerImageChanged(v))),
        Local::DockerReadOnlyChanged(v) => Message::Settings(Box::new(SettingsMessage::SecurityDockerReadOnlyChanged(v))),
        Local::DockerMountChanged(v) => Message::Settings(Box::new(SettingsMessage::SecurityDockerMountChanged(v))),
        Local::DockerMemoryLimitChanged(v) => Message::Settings(Box::new(SettingsMessage::SecurityDockerMemoryLimitChanged(v))),
        Local::DockerCpuLimitChanged(v) => Message::Settings(Box::new(SettingsMessage::SecurityDockerCpuLimitChanged(v))),
        Local::SecuritySandboxEnabledChanged(a) => Message::Settings(Box::new(SettingsMessage::SecuritySandboxEnabledChanged(a))),
        Local::SecurityResourcesMaxMemoryMbChanged(a) => Message::Settings(Box::new(SettingsMessage::SecurityResourcesMaxMemoryMbChanged(a))),
        Local::SecurityResourcesMaxCpuTimeSecondsChanged(a) => Message::Settings(Box::new(SettingsMessage::SecurityResourcesMaxCpuTimeSecondsChanged(a))),
        Local::SecurityResourcesMaxSubprocessesChanged(a) => Message::Settings(Box::new(SettingsMessage::SecurityResourcesMaxSubprocessesChanged(a))),
        Local::SecurityResourcesMemoryMonitoringToggled(a) => Message::Settings(Box::new(SettingsMessage::SecurityResourcesMemoryMonitoringToggled(a))),
        Local::SecurityAuditEnabledToggled(a) => Message::Settings(Box::new(SettingsMessage::SecurityAuditEnabledToggled(a))),
        Local::SecurityAuditLogOpen => Message::Settings(Box::new(SettingsMessage::SecurityAuditLogOpen)),
        Local::SecurityAuditLogPathChanged(a) => Message::Settings(Box::new(SettingsMessage::SecurityAuditLogPathChanged(a))),
        Local::SecurityAuditMaxSizeMbChanged(a) => Message::Settings(Box::new(SettingsMessage::SecurityAuditMaxSizeMbChanged(a))),
        Local::SecurityAuditSignEventsToggled(a) => Message::Settings(Box::new(SettingsMessage::SecurityAuditSignEventsToggled(a))),
        Local::SecuritySave => Message::Settings(Box::new(SettingsMessage::SecuritySave)),
        Local::SecurityHelpOpen => Message::Settings(Box::new(SettingsMessage::SecurityHelpOpen)),
        Local::SecurityHelpClose => Message::Settings(Box::new(SettingsMessage::SecurityHelpClose)),
        Local::CopyCode(value) => Message::CopyCode(value), Local::OpenUrlExternal(value) => Message::View(Box::new(crate::app::message::ViewMessage::OpenUrlExternal(value))), Local::AppendText(value) => Message::Chat(Box::new(crate::app::message::ChatMessage::AppendText(value))),
        Local::None => Message::None,
    }
}
fn inputs(app: &App) -> SecurityView<'_> {
    SecurityView {
        security_settings: &app.security_settings, desktop_locale: app.general_settings.desktop_locale,
        app_theme: &app.appearance.app_theme, last_copied_code_hash: app.clipboard_state.last_copied_code_hash,
        help_text: |title, body, color, i18n| {
            crate::app::components::chat_panel::message_view::selectable_titled_text(
                title, body, color, i18n,
            )
            .map(|message| match message {
                Message::CopyCode(value) => Local::CopyCode(value),
                Message::View(view) => match *view {
                    crate::app::message::ViewMessage::OpenUrlExternal(value) => {
                        Local::OpenUrlExternal(value)
                    }
                    _ => Local::None,
                },
                Message::Chat(chat) => match *chat {
                    crate::app::message::ChatMessage::AppendText(value) => {
                        Local::AppendText(value)
                    }
                    _ => Local::None,
                },
                _ => Local::None,
            })
        },
    }
}
pub fn view(app: &App) -> Element<'_, Message> {
    use super::system_settings_autonomy as autonomy;
    use super::system_settings_common::settings_tab_row;
    use desktop_settings_security::system_settings_security as security;

    let permissions = app.navigation_panels.security_autonomy_active;
    let input = inputs(app);
    let security_tabs = security::tab_buttons(&input, !permissions)
        .into_iter()
        .map(|button| button.map(map));
    let tabs = settings_tab_row(autonomy::tab_buttons(app).chain(security_tabs)).wrap();
    let page = iced::widget::column![tabs].spacing(16).width(iced::Length::Fill);
    if permissions {
        page.extend(autonomy::content(app)).into()
    } else {
        let mut page = page.extend(security::content(&input).into_iter().map(|row| row.map(map)));
        if app.security_settings.active_tab == desktop_settings_security::security_state::SecuritySettingsTab::Bash {
            if let Some(error) = app.autonomy_settings.save_error.as_deref() {
                let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
                page = page.push(super::system_settings_common::settings_error_banner(i18n.__(error)));
            }
            page = page.push(autonomy::command_settings(app))
                .push(security::advanced_checks(&input).map(map));
        }
        page.into()
    }
}

pub fn view_overlays<'a>(app: &'a App, dialog: Element<'a, Message>) -> Element<'a, Message> {
    if app.navigation_panels.security_autonomy_active {
        return super::system_settings_autonomy::view_overlays(app, dialog);
    }
    desktop_settings_security::system_settings_security::host_overlays(&inputs(app), dialog, map)
}


#[cfg(test)]
#[path = "settings_help_routing_tests.rs"]
mod routing_tests;
