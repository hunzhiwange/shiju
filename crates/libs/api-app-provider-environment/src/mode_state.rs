//! Read-only observation of the active application provider.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderModeStatus {
    pub in_use_provider: Option<String>,
}
