//! Read-only observations. Unavailable never means unconfigured or inactive.
use vw_api_app_provider_base::AppProviderSummary;
use vw_api_app_identity::AppId;
use serde::{Deserialize, Serialize};

/// Clients opt in to the extended rows because earlier clients reject unknown fields.
pub const ISOLATED_LAUNCH_CATALOG_HEADER: &str = "x-shiju-catalog-isolated-launch";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProviderSelection {
    Selected { id: String },
    Unconfigured,
    NotApplicable,
    Unavailable { reason: ProviderReadUnavailable },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderReadUnavailable {
    NotImplemented,
    UnsupportedPlatform,
    Unreadable,
    InvalidConfiguration,
    UnsupportedFormat,
    CustomPathNotSupported,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderMembership {
    Present,
    Absent,
    Unknown,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderCatalogRow {
    pub provider: AppProviderSummary,
    pub native_member: ProviderMembership,
    /// The saved provider can only be used through the isolated launcher.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub isolated_launch_only: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderCatalog {
    pub app_id: AppId,
    pub rows: Vec<ProviderCatalogRow>,
    /// Managed direct pointer. Native selection does not establish this pointer.
    pub direct: ProviderSelection,
    /// Selection configured in the native application.
    pub in_use: ProviderSelection,
    pub native_read: Option<ProviderReadUnavailable>,
}

/// Credential-free deployment facts from ShiJu's models.dev catalog.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelDevProviderPreset {
    pub provider_id: String,
    pub name: String,
    pub deployment: String,
    pub base_url: String,
    pub api_key_header: bool,
    pub models: Vec<ModelDevPresetModel>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelDevPresetModel {
    pub id: String,
    pub name: String,
    pub context_window: Option<u64>,
}
