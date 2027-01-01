use model_types::{
    ProviderConnectionChallenge, ProviderConnectionMethod, ProviderConnectionSummary,
};

pub const SHIJU_OFFICIAL_PROVIDER_ID: &str = "shiju";
pub const SHIJU_OFFICIAL_PROVIDER_NAME: &str = "识矩";

pub fn is_shiju_official_provider_id(provider_id: &str) -> bool {
    provider_id.trim().eq_ignore_ascii_case(SHIJU_OFFICIAL_PROVIDER_ID)
}

pub fn provider_visible(provider_id: &str) -> bool {
    desktop_ui_controls::shiju_cloud_enabled() || !is_shiju_official_provider_id(provider_id)
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ProviderSummary {
    pub id: String,
    pub name: String,
    pub source_label: desktop_i18n::settings_models::messages::Feedback,
    pub connected: bool,
}

#[derive(Clone, Default)]
pub struct ProviderConnectState {
    pub directory: Option<String>,
    pub provider_id: String,
    pub provider_name: String,
    pub api_key: String,
    pub account_id: String,
    pub fields: std::collections::BTreeMap<String, String>,
    pub methods: Vec<ProviderConnectionMethod>,
    pub selected_method: Option<String>,
    pub busy: bool,
    pub close_requested: bool,
    pub flow: Option<PendingProviderConnection>,
    pub revoke_confirmation: Option<String>,
    pub poll_task: Option<iced::task::Handle>,
}

impl std::fmt::Debug for ProviderConnectState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ProviderConnectState")
            .field("provider_id", &self.provider_id)
            .field("selected_method", &self.selected_method)
            .field("busy", &self.busy)
            .finish_non_exhaustive()
    }
}

impl ProviderConnectState {
    pub(crate) fn method(&self) -> Option<&ProviderConnectionMethod> {
        let id = self.selected_method.as_deref()?;
        self.methods.iter().find(|method| method.method_id == id)
    }
}

#[derive(Debug, Clone)]
pub struct PendingProviderConnection {
    pub id: String,
    pub expires_at_ms: u64,
    pub retry_after_seconds: u64,
    pub challenge: Option<ProviderConnectionChallenge>,
}

#[derive(Debug, Clone, Default)]
pub struct ProviderHeaderDraft {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CustomProviderTab {
    #[default]
    Basic,
    Authentication,
    Models,
}

pub use crate::state::CustomProviderModelTab;

pub use crate::state::ModelCapabilityDefaults;
pub use crate::state::ModelLimitDefaults;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CustomProviderModelFilter {
    All,
    #[default]
    Enabled,
    Disabled,
}

#[derive(Debug, Clone)]
pub struct CustomProviderModelDraft {
    pub model_id: String,
    pub display_name: String,
    pub family: String,
    pub context_limit: String,
    pub input_limit: String,
    pub output_limit: String,
    pub default_limits: Option<ModelLimitDefaults>,
    pub reasoning: Option<bool>,
    pub reasoning_efforts: Option<Vec<String>>,
    pub tool_call: Option<bool>,
    pub temperature: Option<bool>,
    pub attachment: Option<bool>,
    pub interleaved: Option<bool>,
    pub input_modalities: Option<Vec<String>>,
    pub output_modalities: Option<Vec<String>>,
    pub inherited_capabilities: Option<ModelCapabilityDefaults>,
    pub enabled: bool,
    pub from_catalog: bool,
    pub limits_edited: bool,
    pub original_model_id: Option<String>,
}

impl Default for CustomProviderModelDraft {
    fn default() -> Self {
        Self {
            model_id: String::new(),
            display_name: String::new(),
            family: String::new(),
            context_limit: String::new(),
            input_limit: String::new(),
            output_limit: String::new(),
            default_limits: None,
            reasoning: None,
            reasoning_efforts: None,
            tool_call: None,
            temperature: None,
            attachment: None,
            interleaved: None,
            input_modalities: None,
            output_modalities: None,
            inherited_capabilities: None,
            enabled: true,
            from_catalog: false,
            limits_edited: false,
            original_model_id: None,
        }
    }
}

pub use model_protocols::ModelProtocol as CustomProviderProtocol;

#[derive(Debug, Clone)]
pub struct CustomProviderDraft {
    pub provider_id: String,
    pub display_name: String,
    pub base_url: String,
    pub api_protocols: Vec<CustomProviderProtocol>,
    pub api_protocols_edited: bool,
    pub api_key: String,
    pub headers: Vec<ProviderHeaderDraft>,
    pub models: Vec<CustomProviderModelDraft>,
}

impl Default for CustomProviderDraft {
    fn default() -> Self {
        Self {
            provider_id: String::new(),
            display_name: String::new(),
            base_url: String::new(),
            api_protocols: vec![CustomProviderProtocol::Chat],
            api_protocols_edited: false,
            api_key: String::new(),
            headers: vec![ProviderHeaderDraft::default()],
            models: vec![CustomProviderModelDraft::default()],
        }
    }
}

pub use crate::state::CustomProviderModelModalState;

#[derive(Debug, Clone)]
pub struct ModelCatalogEntry {
    pub provider_id: String,
    pub provider_name: String,
    pub model_id: String,
    pub model_name: String,
}

#[derive(Debug, Clone)]
pub struct ProviderSettingsState {
    pub directory: Option<String>,
    pub loading: bool,
    pub models_syncing: bool,
    pub models_sync_progress: f32,
    pub models_sync_label: desktop_i18n::settings_models::messages::Feedback,
    pub providers: Vec<ProviderSummary>,
    pub connections: Vec<ProviderConnectionSummary>,
    pub connection_generation: u64,
    pub popular_patterns: Vec<String>,
    pub catalog_loading: bool,
    pub catalog_open: bool,
    pub catalog_query: String,
    pub catalog_items: Vec<ModelCatalogEntry>,
    pub connect_modal: Option<ProviderConnectState>,
    pub connect_error: Option<desktop_i18n::settings_models::messages::Feedback>,
    pub disconnect_confirm_provider_id: Option<String>,
    pub custom_provider_modal_open: bool,
    pub custom_provider_tab: CustomProviderTab,
    pub custom_editing_provider_id: Option<String>,
    pub custom_models_discovering: bool,
    pub custom: CustomProviderDraft,
    pub custom_models_filter: CustomProviderModelFilter,
    pub models_context_target: String,
    pub custom_model_modal: Option<CustomProviderModelModalState>,
    pub save_error: Option<desktop_i18n::settings_models::messages::Feedback>,
}

impl Default for ProviderSettingsState {
    fn default() -> Self {
        Self {
            directory: None,
            loading: false,
            models_syncing: false,
            models_sync_progress: 0.0,
            models_sync_label: desktop_i18n::settings_models::messages::Feedback::default(),
            providers: Vec::new(),
            connections: Vec::new(),
            connection_generation: 0,
            popular_patterns: vec![
                "OpenCode Zen".to_string(),
                "Anthropic".to_string(),
                "GitHub Copilot".to_string(),
                "OpenAI".to_string(),
                "Google".to_string(),
                "OpenRouter".to_string(),
                "Vercel AI Gateway".to_string(),
            ],
            catalog_loading: false,
            catalog_open: false,
            catalog_query: String::new(),
            catalog_items: Vec::new(),
            connect_modal: None,
            connect_error: None,
            disconnect_confirm_provider_id: None,
            custom_provider_modal_open: false,
            custom_provider_tab: CustomProviderTab::default(),
            custom_editing_provider_id: None,
            custom_models_discovering: false,
            custom: CustomProviderDraft::default(),
            custom_models_filter: CustomProviderModelFilter::default(),
            models_context_target: String::new(),
            custom_model_modal: None,
            save_error: None,
        }
    }
}

#[cfg(test)]
#[path = "provider_state_tests.rs"]
mod tests;
