use super::ProviderProtocol;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProviderSecretWrite {
    Keep,
    Replace { value: String },
    Clear,
}
impl std::fmt::Debug for ProviderSecretWrite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ProviderSecretWrite([redacted])")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppProviderCreate {
    pub name: String,
    pub protocol: ProviderProtocol,
    pub api_key: ProviderSecretWrite,
    pub base_url: String,
    pub model: String,
    #[serde(
        default,
        deserialize_with = "crate::validation::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub request_options: Option<crate::validation::ProviderRequestOptions>,
    pub add_to_live: bool,
}
