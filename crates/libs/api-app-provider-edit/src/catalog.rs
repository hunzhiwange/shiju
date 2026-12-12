use vw_api_app_provider_base::AppProviderSummary;
use vw_api_app_identity::AppId;
use serde::{Deserialize, Serialize};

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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub isolated_launch_only: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderCatalog {
    pub app_id: AppId,
    pub rows: Vec<ProviderCatalogRow>,
    pub direct: ProviderSelection,
    pub in_use: ProviderSelection,
    pub native_read: Option<ProviderReadUnavailable>,
}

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
