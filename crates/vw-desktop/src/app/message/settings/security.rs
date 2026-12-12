//! 安全设置消息映射与持久化委派。
use crate::app::{App, Message};
use crate::app::config::update_security_config_async;
use super::messages::SettingsMessage;
use desktop_settings_security::security_message::Message as LocalMessage;
use desktop_settings_security::security_update::{update as update_security, apply_security_settings_to_config};
use iced::Task;

pub fn update(app: &mut App, message: SettingsMessage) -> Task<Message> {
    let message = match message {
        SettingsMessage::SecurityBashSecurityEnabledToggled(value0) => LocalMessage::SecurityBashSecurityEnabledToggled(value0),
        SettingsMessage::SecurityBashPolicyCheckToggled(value0, value1) => LocalMessage::SecurityBashPolicyCheckToggled(value0, value1),
        SettingsMessage::SecurityBashValidatorCheckToggled(value0, value1) => LocalMessage::SecurityBashValidatorCheckToggled(value0, value1),
        SettingsMessage::SecurityTabSelected(value0) => LocalMessage::SecurityTabSelected(value0),
        SettingsMessage::SecurityListDraftChanged(value0, value1) => LocalMessage::SecurityListDraftChanged(value0, value1),
        SettingsMessage::SecurityListAdd(value0) => LocalMessage::SecurityListAdd(value0),
        SettingsMessage::SecurityListRemoveRequested(value0, value1) => LocalMessage::SecurityListRemoveRequested(value0, value1),
        SettingsMessage::SecurityListRemoveConfirmed(value0, value1) => LocalMessage::SecurityListRemoveConfirmed(value0, value1),
        SettingsMessage::SecurityListRemoveCanceled => LocalMessage::SecurityListRemoveCanceled,
        SettingsMessage::SecurityDockerImageChanged(v) => LocalMessage::DockerImageChanged(v),
        SettingsMessage::SecurityDockerReadOnlyChanged(v) => LocalMessage::DockerReadOnlyChanged(v),
        SettingsMessage::SecurityDockerMountChanged(v) => LocalMessage::DockerMountChanged(v),
        SettingsMessage::SecurityDockerMemoryLimitChanged(v) => LocalMessage::DockerMemoryLimitChanged(v),
        SettingsMessage::SecurityDockerCpuLimitChanged(v) => LocalMessage::DockerCpuLimitChanged(v),
        SettingsMessage::SecuritySandboxEnabledChanged(value0) => LocalMessage::SecuritySandboxEnabledChanged(value0),
        SettingsMessage::SecurityResourcesMaxMemoryMbChanged(value0) => LocalMessage::SecurityResourcesMaxMemoryMbChanged(value0),
        SettingsMessage::SecurityResourcesMaxCpuTimeSecondsChanged(value0) => LocalMessage::SecurityResourcesMaxCpuTimeSecondsChanged(value0),
        SettingsMessage::SecurityResourcesMaxSubprocessesChanged(value0) => LocalMessage::SecurityResourcesMaxSubprocessesChanged(value0),
        SettingsMessage::SecurityResourcesMemoryMonitoringToggled(value0) => LocalMessage::SecurityResourcesMemoryMonitoringToggled(value0),
        SettingsMessage::SecurityAuditEnabledToggled(value0) => LocalMessage::SecurityAuditEnabledToggled(value0),
        SettingsMessage::SecurityAuditLogPathChanged(value0) => LocalMessage::SecurityAuditLogPathChanged(value0),
        SettingsMessage::SecurityAuditMaxSizeMbChanged(value0) => LocalMessage::SecurityAuditMaxSizeMbChanged(value0),
        SettingsMessage::SecurityAuditSignEventsToggled(value0) => LocalMessage::SecurityAuditSignEventsToggled(value0),
        SettingsMessage::SecuritySyscallAnomalyEnabledToggled(value0) => LocalMessage::SecuritySyscallAnomalyEnabledToggled(value0),
        SettingsMessage::SecuritySyscallAnomalyStrictModeToggled(value0) => LocalMessage::SecuritySyscallAnomalyStrictModeToggled(value0),
        SettingsMessage::SecuritySyscallAnomalyAlertOnUnknownSyscallToggled(value0) => LocalMessage::SecuritySyscallAnomalyAlertOnUnknownSyscallToggled(value0),
        SettingsMessage::SecuritySyscallAnomalyMaxDeniedEventsPerMinuteChanged(value0) => LocalMessage::SecuritySyscallAnomalyMaxDeniedEventsPerMinuteChanged(value0),
        SettingsMessage::SecuritySyscallAnomalyMaxTotalEventsPerMinuteChanged(value0) => LocalMessage::SecuritySyscallAnomalyMaxTotalEventsPerMinuteChanged(value0),
        SettingsMessage::SecuritySyscallAnomalyMaxAlertsPerMinuteChanged(value0) => LocalMessage::SecuritySyscallAnomalyMaxAlertsPerMinuteChanged(value0),
        SettingsMessage::SecuritySyscallAnomalyAlertCooldownSecsChanged(value0) => LocalMessage::SecuritySyscallAnomalyAlertCooldownSecsChanged(value0),
        SettingsMessage::SecuritySyscallAnomalyLogPathChanged(value0) => LocalMessage::SecuritySyscallAnomalyLogPathChanged(value0),
        SettingsMessage::SecuritySave => LocalMessage::SecuritySave,
        SettingsMessage::SecurityHelpOpen => LocalMessage::SecurityHelpOpen,
        SettingsMessage::SecurityHelpClose => LocalMessage::SecurityHelpClose,
        _ => return Task::none(),
    };
    if !update_security(&mut app.security_settings, message) {
        return Task::none();
    }
    let state = app.security_settings.clone();
    update_security_config_async(move |security| apply_security_settings_to_config(security, &state))
}
#[cfg(test)]
#[path = "security_tests.rs"]
mod security_tests;
