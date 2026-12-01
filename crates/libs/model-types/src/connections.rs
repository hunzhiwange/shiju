//! Public model-provider connection contracts.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderConnectionKind {
    ApiKey,
    Account,
    Browser,
    DeviceCode,
    Local,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConnectionMethod {
    pub provider_id: String,
    pub method_id: String,
    pub label: String,
    pub kind: ProviderConnectionKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConnectionSummary {
    pub connection_id: String,
    pub provider_id: String,
    pub method_id: String,
    pub selected: bool,
}

/// Each method validates its own input. Never format this request in logs.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderConnectRequest {
    pub provider_id: String,
    pub method_id: String,
    #[serde(default)]
    pub input: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ProviderConnectResult {
    Connected { connection: ProviderConnectionSummary },
    Pending { flow: ProviderConnectionFlow, challenge: Option<ProviderConnectionChallenge> },
}

/// A challenge is returned only by the start request. URLs can carry authorization
/// state and device user codes must remain out of logs.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConnectionChallenge {
    pub verification_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_code: Option<String>,
}

impl std::fmt::Debug for ProviderConnectionChallenge {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ProviderConnectionChallenge([redacted])")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ProviderConnectionFlow {
    Pending { flow_id: String, expires_at_ms: u64, retry_after_seconds: u64 },
    Connected { connection: ProviderConnectionSummary },
    Cancelled,
    Expired,
    Denied,
}
