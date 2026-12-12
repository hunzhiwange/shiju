#[derive(Debug, Clone)]
pub enum Message {
    DialogueFlowExpandEditToolSectionToggled(bool),
    DialogueFlowExpandShellToolSectionToggled(bool),
    DialogueFlowShowReasoningSummaryToggled(bool),
    CopyCode(String), OpenUrlExternal(String), AppendText(String), None,
}

pub type DialogueFlowPermissionLoaded = Result<String, String>;
pub type DialogueFlowUiSettingsLoaded = Result<(bool, bool, bool), String>;
