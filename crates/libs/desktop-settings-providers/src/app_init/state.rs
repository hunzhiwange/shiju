#[derive(Debug, Clone, Default)]
pub struct EmbeddingRouteDraft {
    pub pattern: String,
    pub provider: String,
    pub model: String,
    pub dimensions: String,
    pub api_key_input: String,
}

#[derive(Debug, Clone, Default)]
pub struct EmbeddingRoutesSettingsState {
    pub routes: Vec<EmbeddingRouteDraft>,
    pub save_error: Option<desktop_i18n::settings_models::messages::Feedback>,
    pub save_success: bool,
}
