use serde::{Deserialize, Serialize};
pub use vw_api_acp_model::{acp_model_source::AcpModelSource, native_options::AcpNativeSelection};
use vw_api_chat_identity::ReasoningEffortDto;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CronJobDto {
    pub timezone: Option<String>,
    pub anchor_date: Option<String>,
    pub weekdays: Option<Vec<u32>>,
    pub hour: Option<u32>,
    pub minute: Option<u32>,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,

    pub id: String,
    pub name: Option<String>,
    #[serde(default)]
    pub job_type: String,
    #[serde(default)]
    pub schedule_kind: String,
    #[serde(default)]
    pub expression: String,
    pub at: Option<String>,
    pub every_ms: Option<u64>,
    #[serde(default)]
    pub command: String,
    pub prompt: Option<String>,
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<ReasoningEffortDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_model_source: Option<AcpModelSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_native_selection: Option<AcpNativeSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_ids: Option<Vec<String>>,
    pub agent: Option<String>,
    #[serde(default)]
    pub acp_agent: Option<String>,
    pub project_path: Option<String>,
    #[serde(default)]
    pub wake: bool,
    #[serde(default)]
    pub fallbacks: Vec<String>,
    #[serde(default)]
    pub full_access: bool,
    #[serde(default)]
    pub delivery_mode: String,
    pub delivery_channel: Option<String>,
    pub delivery_to: Option<String>,
    #[serde(default = "default_true")]
    pub delivery_best_effort: bool,
    #[serde(default)]
    pub delete_after_run: bool,
    pub next_run: String,
    pub last_run: Option<String>,
    pub last_status: Option<String>,
    pub last_output: Option<String>,
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
pub struct CronJobsResponse {
    #[serde(default)]
    pub execution_options_supported: bool,
    #[serde(default)]
    pub acp_native_selection_supported: bool,
    #[serde(default)]
    pub jobs: Vec<CronJobDto>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CronRunDto {
    pub id: i64,
    pub job_id: String,
    pub started_at: String,
    pub finished_at: String,
    pub status: String,
    pub output: Option<String>,
    pub duration_ms: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CronHistoryRunDto {
    pub id: Option<i64>,
    pub execution_id: Option<String>,
    pub job_id: String,
    pub name: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub duration_ms: Option<i64>,
    pub status: String,
    pub output: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CronHistoryResponse {
    pub runs: Vec<CronHistoryRunDto>,
    pub finished_limit: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CronRunsResponse {
    #[serde(default)]
    pub runs: Vec<CronRunDto>,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(transparent)]
pub struct CronWebhookInput(String);

impl CronWebhookInput {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<String> for CronWebhookInput {
    fn from(url: String) -> Self {
        Self(url)
    }
}

impl std::fmt::Debug for CronWebhookInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[REDACTED]")
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct CronAddRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weekdays: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hour: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minute: Option<u32>,
    #[serde(
        default,
        deserialize_with = "cron_window_field",
        skip_serializing_if = "Option::is_none"
    )]
    pub starts_at: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "cron_window_field",
        skip_serializing_if = "Option::is_none"
    )]
    pub ends_at: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "cron_window_field",
        skip_serializing_if = "Option::is_none"
    )]
    pub start_date: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "cron_window_field",
        skip_serializing_if = "Option::is_none"
    )]
    pub end_date: Option<Option<String>>,

    pub name: Option<String>,
    pub job_type: String,
    pub schedule_kind: String,
    pub schedule: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub every_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<ReasoningEffortDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_model_source: Option<AcpModelSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_native_selection: Option<AcpNativeSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acp_agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wake: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallbacks: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_access: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_channel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_webhook: Option<CronWebhookInput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_best_effort: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delete_after_run: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct CronUpdateRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weekdays: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hour: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minute: Option<u32>,
    #[serde(
        default,
        deserialize_with = "cron_window_field",
        skip_serializing_if = "Option::is_none"
    )]
    pub starts_at: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "cron_window_field",
        skip_serializing_if = "Option::is_none"
    )]
    pub ends_at: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "cron_window_field",
        skip_serializing_if = "Option::is_none"
    )]
    pub start_date: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "cron_window_field",
        skip_serializing_if = "Option::is_none"
    )]
    pub end_date: Option<Option<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub every_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(
        default,
        deserialize_with = "deserialize_nullable_patch",
        skip_serializing_if = "Option::is_none"
    )]
    pub reasoning_effort: Option<Option<ReasoningEffortDto>>,
    #[serde(default, deserialize_with = "deserialize_nullable_patch", skip_serializing_if = "Option::is_none")]
    pub acp_model_source: Option<Option<AcpModelSource>>,
    #[serde(default, deserialize_with = "deserialize_nullable_patch", skip_serializing_if = "Option::is_none")]
    pub acp_native_selection: Option<Option<AcpNativeSelection>>,
    #[serde(default, deserialize_with = "deserialize_nullable_patch", skip_serializing_if = "Option::is_none")]
    pub tool_ids: Option<Option<Vec<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acp_agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wake: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallbacks: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_access: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_channel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_webhook: Option<CronWebhookInput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_best_effort: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delete_after_run: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

fn cron_window_field<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error> {
    deserialize_nullable_patch(deserializer)
}

pub(crate) fn deserialize_nullable_patch<'de, D, T>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct CronPreviewRequest {
    pub schedule_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub every_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weekdays: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hour: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minute: Option<u32>,
    #[serde(
        default,
        deserialize_with = "cron_window_field",
        skip_serializing_if = "Option::is_none"
    )]
    pub starts_at: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "cron_window_field",
        skip_serializing_if = "Option::is_none"
    )]
    pub ends_at: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "cron_window_field",
        skip_serializing_if = "Option::is_none"
    )]
    pub start_date: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "cron_window_field",
        skip_serializing_if = "Option::is_none"
    )]
    pub end_date: Option<Option<String>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CronPreviewResponse {
    pub normalized: CronPreviewRequest,
    pub timezone: String,
    pub candidates: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CronJobMutationResponse {
    pub status: String,
    pub job: Option<CronJobDto>,
}
