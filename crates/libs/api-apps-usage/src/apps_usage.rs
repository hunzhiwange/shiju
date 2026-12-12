use vw_api_transport::TimestampMs;
use serde::{Deserialize, Serialize};
use std::fmt;
use url::Url;

pub mod presentation;
pub mod settings;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(into = "f64")]
pub struct UsageNumber(f64);

impl<'de> Deserialize<'de> for UsageNumber {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let number = serde_json::Number::deserialize(deserializer)?;
        let value = number
            .as_f64()
            .ok_or_else(|| serde::de::Error::custom(NonFiniteUsageNumber))?;
        Self::try_from(value).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NonFiniteUsageNumber;

impl fmt::Display for NonFiniteUsageNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("usage number must be finite")
    }
}

impl std::error::Error for NonFiniteUsageNumber {}

impl TryFrom<f64> for UsageNumber {
    type Error = NonFiniteUsageNumber;

    fn try_from(value: f64) -> Result<Self, Self::Error> {
        if value.is_finite() { Ok(Self(value)) } else { Err(NonFiniteUsageNumber) }
    }
}

impl From<UsageNumber> for f64 {
    fn from(value: UsageNumber) -> Self {
        value.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageCredentialState {
    Valid,
    Expired,
    RefreshPending,
    NotFound,
    ParseError,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageQueryKind {
    OfficialSubscription,
    Balance,
    CodingPlan,
    CustomScript,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UsageSnapshotQuery {
    #[serde(default = "vw_api_transport::local_project_id")]
    pub project_id: vw_api_transport::ProjectId,
    #[serde(default = "vw_api_transport::local_host_id")]
    pub target_host_id: String,
    pub app_id: vw_api_app_identity::AppId,
    pub provider_id: String,
    pub account_id: Option<String>,
    pub kind: Option<UsageQueryKind>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSnapshotResponse {
    pub capabilities: Vec<UsageQueryKind>,
    pub snapshot: Option<UsageSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSnapshot {
    pub result: UsageQueryResult,
    pub stale: bool,
    pub refresh_failure: Option<UsageQueryResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum UsageSource {
    Official(String),
    Provider(String),
    Script(String),
    Estimate(String),
    Billing(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageQueryResult {
    pub source: UsageSource,
    pub queried_at: Option<TimestampMs>,
    pub credential_state: UsageCredentialState,
    pub credential_message: Option<String>,
    pub outcome: UsageQueryOutcome,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum UsageQueryOutcome {
    Success { data: UsageQueryData },
    Failure { kind: UsageQueryKind, error: UsageQueryError },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum UsageQueryData {
    OfficialSubscription(UsageSubscription),
    Balance(Vec<UsageWallet>),
    CodingPlan(Vec<UsageQuotaWindow>),
    CustomScript(Vec<UsageScriptPackage>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSubscription {
    pub subscription_type: Option<String>,
    pub rate_limit_tier: Option<String>,
    pub windows: Vec<UsageQuotaWindow>,
    pub extra_usage: Option<UsageExtraUsage>,
    pub credits_balance: Option<UsageNumber>,
    pub reset_credits: Option<Vec<Option<String>>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageQuotaWindow {
    pub name: String,
    pub plan_label: Option<String>,
    pub utilization: Option<UsageNumber>,
    pub used: Option<UsageNumber>,
    pub total: Option<UsageNumber>,
    pub remaining: Option<UsageNumber>,
    pub unit: Option<String>,
    pub resets_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageExtraUsage {
    pub is_enabled: bool,
    pub monthly_limit: Option<UsageNumber>,
    pub used_credits: Option<UsageNumber>,
    pub utilization: Option<UsageNumber>,
    pub currency: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageWallet {
    pub currency: String,
    pub remaining: Option<UsageNumber>,
    pub total: Option<UsageNumber>,
    pub used: Option<UsageNumber>,
    pub granted: Option<UsageNumber>,
    pub topped_up: Option<UsageNumber>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageScriptPackage {
    pub plan_name: Option<String>,
    pub extra: Option<String>,
    pub is_valid: Option<bool>,
    pub invalid_message: Option<String>,
    pub total: Option<UsageNumber>,
    pub used: Option<UsageNumber>,
    pub remaining: Option<UsageNumber>,
    pub unit: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageQueryError {
    pub code: UsageQueryErrorCode,
    pub message: String,
    pub correlation_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageQueryErrorCode {
    CredentialUnavailable,
    MissingConfiguration,
    Unsupported,
    Timeout,
    Transport,
    UpstreamUnauthorized,
    UpstreamRateLimited,
    UpstreamUnavailable,
    UpstreamRejected,
    InvalidResponse,
}

pub fn recharge_detail_url(raw: &str) -> Option<Url> {
    let (scheme, location) = raw.split_once("://")?;
    let authority = location.split(['/', '?', '#']).next()?;
    if !scheme.eq_ignore_ascii_case("https")
        || authority.is_empty()
        || authority.contains('@')
        || raw.contains('\\')
        || raw.chars().any(|character| character.is_control() || character.is_whitespace())
    {
        return None;
    }
    Url::parse(raw).ok().filter(|url| url.host_str().is_some())
}
