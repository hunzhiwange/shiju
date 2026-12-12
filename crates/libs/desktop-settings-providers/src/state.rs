use serde_json::Value;

#[derive(Debug, Clone)]
pub struct ModelSummary {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub toolcall: bool,
    pub attachment: bool,
    pub context_limit: u64,
    pub detail: Value,
}

impl ModelSummary {
    pub fn supports_text_chat(&self) -> bool {
        let capabilities = &self.detail["capabilities"];
        capabilities["input"]["text"].as_bool() != Some(false)
            && capabilities["output"]["text"].as_bool() != Some(false)
    }
}

#[derive(Debug, Clone)]
pub struct ProviderModelsSummary {
    pub id: String,
    pub name: String,
    pub models: Vec<ModelSummary>,
}

impl ProviderModelsSummary {
    pub fn catalog_unavailable(&self) -> bool {
        self.id == "openai"
            && self.models.iter().all(|model| model.detail["status"] == "unavailable")
    }
}

#[derive(Debug, Clone)]
pub struct ModelDetailRow {
    pub label: desktop_i18n::settings_models::messages::Feedback,
    pub value: desktop_i18n::settings_models::messages::Feedback,
}

#[derive(Debug, Clone)]
pub struct ModelDetailModalState {
    pub provider_id: String,
    pub provider_name: String,
    pub model_id: String,
    pub model_name: String,
    pub rows: Vec<ModelDetailRow>,
    pub raw_json: String,
    pub show_raw: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModelConfigTab {
    #[default]
    Models,
    ModelRoutes,
    QueryClassification,
    Multimodal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModelCapabilityFilter {
    #[default]
    All,
    Chat,
    Vision,
    Generation,
    Audio,
    Embedding,
}

#[derive(Debug, Clone)]
#[derive(Default)]
pub struct ModelSettingsState {
    pub active_tab: ModelConfigTab,
    pub loading: bool,
    pub saving: bool,
    pub expanded_provider_ids: std::collections::HashSet<String>,
    pub input_collapsed_provider_ids: std::collections::BTreeSet<String>,
    pub query: String,
    pub capability_filter: ModelCapabilityFilter,
    pub providers: Vec<ProviderModelsSummary>,
    pub catalog_directory: Option<String>,
    pub default_model: Option<String>,
    pub save_error: Option<desktop_i18n::settings_models::messages::Feedback>,
    pub detail_modal: Option<ModelDetailModalState>,
}

#[derive(Debug, Clone, Default)]
pub struct ModelRoute {
    pub pattern: String,
    pub provider: String,
    pub model: String,
    pub priority_input: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CustomProviderModelTab {
    #[default]
    Info,
    Limits,
    Capabilities,
}

#[derive(Debug, Clone, Default)]
pub struct ModelCapabilityDefaults {
    pub reasoning: bool,
    pub tool_call: bool,
    pub temperature: bool,
    pub attachment: bool,
    pub interleaved: bool,
    pub input_modalities: Vec<String>,
    pub output_modalities: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CustomProviderModelModalState {
    pub active_tab: CustomProviderModelTab,
    pub edit_index: Option<usize>,
    pub model_id: String,
    pub display_name: String,
    pub family: String,
    pub context_limit: String,
    pub input_limit: String,
    pub output_limit: String,
    pub reasoning: Option<bool>,
    pub tool_call: Option<bool>,
    pub temperature: Option<bool>,
    pub attachment: Option<bool>,
    pub interleaved: Option<bool>,
    pub input_modalities: Option<Vec<String>>,
    pub output_modalities: Option<Vec<String>>,
    pub inherited_capabilities: Option<ModelCapabilityDefaults>,
    pub original_model_id: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ModelRoutesSettingsState {
    pub persistence: crate::routing_persistence::RoutingPersistence,
    pub routes: Vec<ModelRoute>,
    pub save_error: Option<desktop_i18n::settings_models::messages::Feedback>,
}
