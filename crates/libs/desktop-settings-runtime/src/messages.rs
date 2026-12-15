#[derive(Debug, Clone)]
pub enum HooksMessage {
    SelectAuditTab(bool),
    EnabledToggled(bool),
    CommandLoggerToggled(bool),
    PluginHooksToggled(bool),
    CatalogRefresh,
    CatalogLoaded(HookCatalogLoaded),
    AuditRefresh,
    AuditLoaded(HookAuditLoaded),
    OpenLogDirectory,
    OpenWorkingDirectory(String),
    WorkingDirectoryOpenFinished(Result<(), String>),
    LogDirectoryOpenFinished(Result<(), String>),
    TrustRequested { plugin_id: String, hook_hash: String },
    RevokeRequested { plugin_id: String, hook_hash: String },
    MutationCompleted(HookMutationCompleted),
}

#[derive(Debug, Clone)]
pub enum MultimodalMessage {
    MaxImagesChanged(u32),
    MaxImageSizeMbChanged(u32),
    AllowRemoteFetchToggled(bool),
    OcrEnabledToggled(bool),
    ModelSupportsImagesToggled(bool),
    OcrModelChanged(String),
    EmbeddingModelChanged(String),
    EmbeddingModelSaved { request: u64, model: String, result: Result<(), String> },
    EmbeddingModelsLoaded { request: u64, result: Result<Vec<String>, String> },
    MediaCatalogRefresh,
    MediaCatalogLoaded {
        request: u64,
        result: Result<(vw_api_media::MediaModels, config_tools::MediaModelDefaults), &'static str>,
    },
    MediaModelChanged {
        operation: config_tools::MediaDefaultOperation,
        model: Option<config_tools::MediaModelRef>,
    },
    MediaModelSaved {
        request: u64,
        operation: config_tools::MediaDefaultOperation,
        model: Option<config_tools::MediaModelRef>,
        result: Result<(), String>,
    },
}

pub type HookCatalogLoaded = Result<Vec<gateway_desktop_settings::HookCatalogEntryDto>, String>;
pub type HookAuditLoaded = Result<Vec<gateway_desktop_settings::HookAuditEntryDto>, String>;
pub type HookMutationCompleted = Result<gateway_desktop_settings::HookMutationResponseDto, String>;
#[derive(Debug, Clone)]
pub enum SettingsMessage {
ObservabilityBackendChanged(String),
ObservabilityRuntimeTraceModeChanged(String),
ObservabilityRuntimeTracePathChanged(String),
ObservabilityRuntimeTraceMaxEntriesChanged(u32),
ObservabilityHelpOpen,
ObservabilityHelpClose,
Hooks(HooksMessage),
Multimodal(MultimodalMessage),
}
