use config_security::{AutonomyLevel, ShellRedirectPolicy};
#[derive(Debug, Clone)]
pub enum Message {
    AutonomyBlockHighRiskCommandsToggled(bool),
    AutonomyHelpClose,
    AutonomyHelpOpen,
    AutonomyLevelChanged(AutonomyLevel),
    AutonomyListAdd(desktop_settings_security::app_init::state::AutonomyListKind),
    AutonomyListDraftChanged(desktop_settings_security::app_init::state::AutonomyListKind, String),
    AutonomyListRemoveCanceled,
    AutonomyListRemoveConfirmed(desktop_settings_security::app_init::state::AutonomyListKind, usize),
    AutonomyListRemoveRequested(desktop_settings_security::app_init::state::AutonomyListKind, usize),
    AutonomyMaxActionsPerHourChanged(u32),
    AutonomyMaxCostPerDayCentsChanged(u32),
    AutonomyNonCliApprovalApproversChanged(String),
    AutonomyNonCliNaturalLanguageApprovalModeByChannelChanged(String),
    AutonomyNonCliNaturalLanguageApprovalModeChanged(
        config_security::NonCliNaturalLanguageApprovalMode,
    ),
    AutonomyRequireApprovalForMediumRiskToggled(bool),
    AutonomyShellRedirectPolicyChanged(ShellRedirectPolicy),
    AutonomyTabSelected(desktop_settings_security::app_init::state::AutonomySettingsTab),
    AutonomyWorkspaceOnlyToggled(bool),
    AutonomySave,
    CopyCode(String), OpenUrlExternal(String), AppendText(String), None,
}

impl desktop_ui_controls::selectable_text::markdown_selection::SelectionMessage for Message {
    fn none() -> Self {
        Self::None
    }

    fn copy(text: String) -> Self {
        Self::CopyCode(text)
    }

    fn context(effect: desktop_ui_controls::text_editor_context_menu::TextContextEffect) -> Self {
        use desktop_ui_controls::text_editor_context_menu::TextContextEffect;
        match effect {
            TextContextEffect::Copy(text) => Self::CopyCode(text),
            TextContextEffect::Append(text) => Self::AppendText(text),
            TextContextEffect::OpenUrl(url) => Self::OpenUrlExternal(url),
        }
    }

    fn selection(_: String, _: usize, _: usize, _: Option<String>) -> Self {
        Self::None
    }
}
