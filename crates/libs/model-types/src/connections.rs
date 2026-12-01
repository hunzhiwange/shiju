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
    /// Exact HTTPS authorities approved by the gateway adapter for interactive authorization.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trusted_login_hosts: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_fields: Vec<ProviderConnectionField>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConnectionField {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub secret: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
}

impl ProviderConnectionMethod {
    pub fn trusted_login_url(&self, value: &str) -> Option<reqwest::Url> {
        if !matches!(
            self.kind,
            ProviderConnectionKind::Browser | ProviderConnectionKind::DeviceCode
        ) || value.chars().any(char::is_control)
            || value.trim() != value
        {
            return None;
        }
        let url = reqwest::Url::parse(value).ok()?;
        let allowed = url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.host_str().is_some_and(|host| {
                let authority = match url.port() {
                    Some(port) => format!("{host}:{port}"),
                    None => host.to_owned(),
                };
                self.trusted_login_hosts.iter().any(|allowed| allowed.eq_ignore_ascii_case(&authority))
            });
        allowed.then_some(url)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConnectionSummary {
    pub connection_id: String,
    pub provider_id: String,
    pub method_id: String,
    pub selected: bool,
    /// Whether this account connection currently has a usable inference credential.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inference_available: Option<bool>,
    /// Provider that owns the account for this connection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_provider: Option<String>,
    /// Non-secret account identifier that scopes this connection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_scope: Option<String>,
    /// Unit the provider uses to charge the account for inference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub billing_unit: Option<String>,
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
