#[derive(Debug, Clone)]
pub struct UsageStepRawModal {
    pub step_index: u32,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct UsageModelInfo {
    pub provider_id: String,
    pub provider_name: String,
    pub model_id: String,
    pub model_name: String,
    pub context_limit: u64,
    pub input_limit: u64,
    pub output_limit: u64,
    pub limit_is_default: bool,
    pub cost_input_per_million: f64,
    pub cost_output_per_million: f64,
    pub cost_cache_read_per_million: f64,
    pub cost_cache_write_per_million: f64,
}


#[derive(Clone, Debug)]
pub enum Message {
    SessionRightClicked(String, f32, f32), SessionRenamePressed(String),
    SessionCopyPressed(String), SessionArchivePressed(String), SessionDeletePressed(String),
    SessionMenuClose, UsageStepRawClose, CopyCode(String),
    UsageTurnStepRawOpen(String, u32), UsageTurnStepToggled(String, u32),
    ReplaySessionFromSnapshot(String), OpenPathInFinder(String),
}
pub struct ViewInput<'a> {
    pub desktop_locale: config_ui::DesktopLocale,
    pub usage: &'a session_ui_types::TokenUsage,
    pub usage_model_info: Option<&'a UsageModelInfo>,
    pub model: String,
    pub active_session_id: Option<&'a String>,
    pub session_menu_id: Option<&'a String>,
    pub session_menu_anchor: Option<iced::Point>,
    pub usage_step_expanded: &'a std::collections::HashSet<u32>,
    pub usage_step_raw_loading: &'a std::collections::HashSet<(String, String, u32)>,
    pub usage_step_raw_payloads: &'a std::collections::HashMap<(String, String, u32), Result<Option<serde_json::Value>, String>>,
    pub step_llm_raw: &'a std::collections::HashMap<(String, String, u32), serde_json::Value>,
    pub usage_step_raw_modal: Option<&'a UsageStepRawModal>,
    pub last_copied_code_hash: Option<u64>,
}
