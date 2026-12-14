use serde::{Deserialize, Serialize};

pub const DEFAULT_USAGE_SCAN_REFRESH_SECONDS: u32 = 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UsageUnixSeconds(pub i64);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UsageProvider {
    Unknown,
    Known { provider_id: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageSourceKind {
    Native,
    Relay,
    Shiju,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageSourceRef {
    pub source_id: String,
    pub kind: UsageSourceKind,
    pub app: String,
    pub native_request_id: Option<String>,
    pub native_session_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageInputSemantics {
    Fresh,
    Total,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageReasoningSemantics {
    IncludedInOutput,
    SeparateFromOutput,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageTokens {
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub reasoning: Option<u64>,
    pub cache_read: Option<u64>,
    pub cache_creation: Option<u64>,
    pub cache_creation_1h: Option<u64>,
    pub input_semantics: UsageInputSemantics,
    pub reasoning_semantics: UsageReasoningSemantics,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageCost {
    pub source: UsageCostSource,
    pub amount_usd: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageCostSource {
    Unknown,
    Native,
    Calculated,
    Estimated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageModels {
    pub request_model: Option<String>,
    pub response_model: Option<String>,
    pub pricing_model: Option<String>,
    pub pricing_multiplier: Option<String>,
    pub multiplier_basis: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageMeasurementKind {
    Measured,
    Estimated,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageMeasurement {
    pub value: f64,
    pub kind: UsageMeasurementKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsagePerformance {
    pub first_token_ms: Option<UsageMeasurement>,
    pub latency_ms: Option<UsageMeasurement>,
    pub output_tokens_per_second: Option<UsageMeasurement>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageRequestStatus {
    Succeeded,
    Failed,
    Cancelled,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageRecord {
    pub id: String,
    pub started_at_unix_seconds: UsageUnixSeconds,
    pub provider: UsageProvider,
    pub sources: Vec<UsageSourceRef>,
    pub models: UsageModels,
    pub status: UsageRequestStatus,
    pub billable: bool,
    pub tokens: Option<UsageTokens>,
    pub cost: UsageCost,
    pub performance: UsagePerformance,
    pub suspected_duplicate_of: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum UsageRange {
    All,
    Absolute {
        start_unix_seconds: UsageUnixSeconds,
        end_unix_seconds: UsageUnixSeconds,
    },
    Custom {
        start_unix_seconds: Option<UsageUnixSeconds>,
        end_unix_seconds: Option<UsageUnixSeconds>,
        live_end_time: bool,
    },
    Rolling { seconds: u64 },
    Calendar {
        period: UsageCalendarPeriod,
        time_zone: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageCalendarPeriod {
    Today,
    Last7Days,
    Last14Days,
    Last30Days,
    Yesterday,
    ThisWeek,
    ThisMonth,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageResolvedRange {
    pub start_unix_seconds: Option<UsageUnixSeconds>,
    pub end_unix_seconds: UsageUnixSeconds,
    pub time_zone: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct UsageFilter {
    pub app: Option<String>,
    pub source_kind: Option<UsageSourceKind>,
    pub provider: Option<UsageProvider>,
    pub request_model: Option<String>,
    pub response_model: Option<String>,
    pub pricing_model: Option<String>,
    pub native_session_id: Option<String>,
    pub status: Option<UsageRequestStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_code: Option<u16>,
    pub billable: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsageQuery {
    pub range: UsageRange,
    pub filter: UsageFilter,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsagePage<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
    pub resolved_range: UsageResolvedRange,
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageRequestCounts {
    pub total_requests: u64,
    pub billable_requests: u64,
    pub unknown_cost_requests: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageErrorCode {
    InvalidParameters,
    Unauthenticated,
    Forbidden,
    NotFound,
    RevisionConflict,
    SourceUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageError {
    pub code: UsageErrorCode,
    pub message: String,
}

#[cfg(test)]
mod usage_tests;
