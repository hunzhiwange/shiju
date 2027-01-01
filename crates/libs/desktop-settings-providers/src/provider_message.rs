use crate::provider_state::*;
use crate::state::CustomProviderModelTab;
use desktop_i18n::settings_models::messages::Feedback;
pub type ProvidersLoaded = Result<
    (
        std::collections::HashMap<String, model_types::Info>,
        Vec<String>,
        bool,
        Vec<ModelCatalogEntry>,
        Vec<model_types::ProviderConnectionSummary>,
    ),
    Feedback,
>;
#[derive(Clone)]
pub enum ConnectionEvent {
    ChooseMethod(String),
    AccountChanged(String),
    FieldChanged(String, String),
    OpenBrowser,
    Use(String),
    Reauthorize(String),
    ConfirmRevoke(String),
    Revoke(String),
    CancelRevoke,
    Methods(u64, Result<Vec<model_types::ProviderConnectionMethod>, Feedback>),
    Started(u64, Result<model_types::ProviderConnectResult, Feedback>),
    Status(u64, bool, Result<model_types::ProviderConnectionFlow, Feedback>),
    AccountUpdated(u64, Result<(), Feedback>),
}

impl std::fmt::Debug for ConnectionEvent {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ConnectionEvent")
    }
}

#[derive(Clone, Debug)]
pub enum SettingsMessage {
    ProviderConnection(ConnectionEvent),
    ProvidersRefresh,
    ProviderModelsSyncRemote,
    ProviderModelsSyncTick,
    ProviderModelsSyncDone(Option<String>, ProvidersLoaded),
    ProvidersRefreshed(Option<String>, ProvidersLoaded),
    ProviderConnectOpen(String),
    ProviderConnectClose,
    ProviderConnectApiKeyChanged(String),
    ProviderConnectSubmit,
    ProviderConnectDone(Option<String>, ProvidersLoaded),
    ProviderDisconnectRequested(String),
    ProviderDisconnectCanceled,
    ProviderDisconnectConfirmed(String),
    ProviderDisconnectDone(Option<String>, ProvidersLoaded),
    ProviderDisconnect(String),
    CustomProviderOpen,
    CustomProviderEditOpen(String),
    CustomProviderEditLoaded(
        Option<String>,
        Result<CustomProviderDraft, desktop_i18n::settings_models::messages::Feedback>,
    ),
    CustomProviderClose,
    CustomProviderTabSelected(CustomProviderTab),
    CustomProviderIdChanged(String),
    CustomProviderNameChanged(String),
    CustomProviderBaseUrlChanged(String),
    CustomProviderProtocolToggled(crate::provider_state::CustomProviderProtocol, bool),
    CustomProviderApiKeyChanged(String),
    CustomProviderHeaderAdd,
    CustomProviderHeaderRemove(usize),
    CustomProviderHeaderKeyChanged(usize, String),
    CustomProviderHeaderValueChanged(usize, String),
    CustomProviderModelOpen(Option<usize>),
    CustomProviderModelClose,
    CustomProviderModelTabSelected(CustomProviderModelTab),
    CustomProviderModelModalIdChanged(String),
    CustomProviderModelModalNameChanged(String),
    CustomProviderModelModalFamilyChanged(String),
    CustomProviderModelContextTargetChanged(String),
    CustomProviderModelsContextTargetChanged(String),
    CustomProviderModelModalContextLimitChanged(String),
    CustomProviderModelModalInputLimitChanged(String),
    CustomProviderModelModalOutputLimitChanged(String),
    CustomProviderModelModalReasoningChanged(bool),
    CustomProviderModelModalReasoningEffortToggled(String, bool),
    CustomProviderModelModalToolCallChanged(bool),
    CustomProviderModelModalTemperatureChanged(bool),
    CustomProviderModelModalAttachmentChanged(bool),
    CustomProviderModelModalInterleavedChanged(bool),
    CustomProviderModelModalInputModalityToggled(String, bool),
    CustomProviderModelModalOutputModalityToggled(String, bool),
    CustomProviderModelShrinkContext,
    CustomProviderModelResetLimits,
    CustomProviderModelsShrinkContext,
    CustomProviderModelModalSave,
    CustomProviderModelRemove(usize),
    CustomProviderModelEnabledToggled(usize, bool),
    CustomProviderModelFilterSelected(CustomProviderModelFilter),
    CustomProviderModelsDiscover,
    CustomProviderModelsDiscovered {
        provider_id: String,
        result: Result<Vec<String>, desktop_i18n::settings_models::messages::Feedback>,
    },
    CustomProviderSave,
    CustomProviderSaveDone(Option<String>, ProvidersLoaded),
    PopularProviderRemove(usize),
    PopularProvidersSaved(Result<(), desktop_i18n::settings_models::messages::Feedback>),
    ProviderCatalogOpen,
    ProviderCatalogClose,
    ProviderCatalogQueryChanged(String),
    ProviderCatalogLoaded(
        Option<String>,
        Result<Vec<ModelCatalogEntry>, desktop_i18n::settings_models::messages::Feedback>,
    ),
    ProviderCatalogAddToPopular(String),
}
#[derive(Clone, Debug)]
pub enum Message {
    Settings(SettingsMessage),
    Warning(Feedback),
    SyncAccount,
    OpenBrowser(AuthorizationUrl),
}

#[derive(Clone)]
pub struct AuthorizationUrl(pub(crate) String);

impl AuthorizationUrl {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for AuthorizationUrl {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("AuthorizationUrl([redacted])")
    }
}
