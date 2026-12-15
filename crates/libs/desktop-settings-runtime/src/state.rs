#[derive(Debug, Clone)]
pub struct HooksSettingsState {
    pub audit_tab_selected: bool,
    pub enabled: bool,
    pub command_logger: bool,
    pub plugins_enabled: bool,
    pub catalog: Vec<gateway_desktop_settings::HookCatalogEntryDto>,
    pub catalog_loading: bool,
    pub catalog_error: Option<String>,
    pub audit: Vec<gateway_desktop_settings::HookAuditEntryDto>,
    pub audit_loading: bool,
    pub audit_error: Option<String>,
    pub mutation_loading: bool,
    pub mutation_error: Option<String>,
    pub save_error: Option<String>,
}
impl Default for HooksSettingsState {
    fn default() -> Self {
        Self {
            audit_tab_selected: false,
            enabled: true,
            command_logger: false,
            plugins_enabled: true,
            catalog: Vec::new(),
            catalog_loading: false,
            catalog_error: None,
            audit: Vec::new(),
            audit_loading: false,
            audit_error: None,
            mutation_loading: false,
            mutation_error: None,
            save_error: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MultimodalSettingsState {
    pub max_images: u32,
    pub max_image_size_mb: u32,
    pub allow_remote_fetch: bool,
    pub ocr_enabled: bool,
    pub model_supports_images: bool,
    pub ocr_model: String,
    pub embedding_model: String,
    pub embedding_models: Option<Result<Vec<String>, String>>,
    pub media_models: config_tools::MediaModelDefaults,
    pub media_catalog: Option<Result<vw_api_media::MediaModels, &'static str>>,
    pub media_catalog_request: u64,
    pub saving_media_model: bool,
    pub save_error: Option<String>,
}
impl Default for MultimodalSettingsState {
    fn default() -> Self {
        Self {
            max_images: config_tools::MultimodalConfig::default().max_images as u32,
            max_image_size_mb: 5,
            allow_remote_fetch: true,
            ocr_enabled: config_tools::MultimodalOcrConfig::default().enabled,
            model_supports_images: true,
            ocr_model: String::new(),
            embedding_model: String::new(),
            embedding_models: None,
            media_models: Default::default(),
            media_catalog: None,
            media_catalog_request: 0,
            saving_media_model: false,
            save_error: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ObservabilitySettingsState {
    pub backend: String,
    pub runtime_trace_mode: String,
    pub runtime_trace_path_input: String,
    pub runtime_trace_max_entries: u32,
    pub show_help_modal: bool,
    pub save_error: Option<String>,
}
impl Default for ObservabilitySettingsState {
    fn default() -> Self {
        Self {
            backend: "none".to_string(),
            runtime_trace_mode: "none".to_string(),
            runtime_trace_path_input: "state/runtime-trace.jsonl".to_string(),
            runtime_trace_max_entries: 200,
            show_help_modal: false,
            save_error: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct CostPriceInput {
    pub model: String,
    pub input_price: String,
    pub output_price: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CostSettingsState {
    pub enabled: bool,
    pub daily_limit_usd_input: String,
    pub monthly_limit_usd_input: String,
    pub warn_at_percent_input: String,
    pub allow_override: bool,
    pub prices: Vec<CostPriceInput>,
    pub show_help_modal: bool,
    pub save_error: Option<String>,
}

impl Default for CostSettingsState {
    fn default() -> Self {
        Self {
            enabled: false,
            daily_limit_usd_input: "10".to_string(),
            monthly_limit_usd_input: "100".to_string(),
            warn_at_percent_input: "80".to_string(),
            allow_override: false,
            prices: Vec::new(),
            show_help_modal: false,
            save_error: None,
        }
    }
}
