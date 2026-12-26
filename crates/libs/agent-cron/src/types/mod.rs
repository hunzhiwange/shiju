use vw_api_acp_model::{acp_model_source::AcpModelSource, native_options::AcpNativeSelection};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use vw_api_chat::chat::ReasoningEffortDto;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum JobType {
    #[default]
    Shell,
    Agent,
}

impl From<JobType> for &'static str {
    fn from(value: JobType) -> Self {
        match value {
            JobType::Shell => "shell",
            JobType::Agent => "agent",
        }
    }
}

impl TryFrom<&str> for JobType {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value.to_lowercase().as_str() {
            "shell" => Ok(JobType::Shell),
            "agent" => Ok(JobType::Agent),
            _ => Err(format!("Invalid job type '{}'. Expected one of: 'shell', 'agent'", value)),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum SessionTarget {
    #[default]
    Isolated,
    Main,
}

impl SessionTarget {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Isolated => "isolated",
            Self::Main => "main",
        }
    }

    pub fn parse(raw: &str) -> Self {
        if raw.eq_ignore_ascii_case("main") { Self::Main } else { Self::Isolated }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Schedule {
    Cron {
        expr: String,
        #[serde(default)]
        tz: Option<String>,
    },
    Biweekly {
        anchor_date: NaiveDate,
        weekdays: Vec<u32>,
        hour: u32,
        minute: u32,
        timezone: String,
    },
    At {
        at: DateTime<Utc>,
    },
    Every {
        every_ms: u64,
    },
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeliveryConfig {
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default = "default_true")]
    pub best_effort: bool,
}

impl std::fmt::Debug for DeliveryConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeliveryConfig")
            .field("mode", &self.mode)
            .field("channel", &self.channel)
            .field("to", &crate::delivery::public_target(self))
            .field("best_effort", &self.best_effort)
            .finish()
    }
}

impl Default for DeliveryConfig {
    fn default() -> Self {
        Self { mode: "none".to_string(), channel: None, to: None, best_effort: true }
    }
}

fn default_true() -> bool {
    true
}

pub fn normalize_fallbacks(fallbacks: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for fallback in fallbacks {
        let value = fallback.trim();
        if !value.is_empty() && !out.iter().any(|existing: &String| existing == value) {
            out.push(value.to_string());
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CronJob {
    pub id: String,
    pub expression: String,
    pub schedule: Schedule,
    pub command: String,
    pub prompt: Option<String>,
    pub name: Option<String>,
    pub job_type: JobType,
    pub session_target: SessionTarget,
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
    pub acp_agent: Option<String>,
    pub project_path: Option<String>,
    pub wake: bool,
    pub fallbacks: Vec<String>,
    pub full_access: bool,
    pub enabled: bool,
    pub delivery: DeliveryConfig,
    pub delete_after_run: bool,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub starts_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub ends_at: Option<DateTime<Utc>>,
    pub next_run: DateTime<Utc>,
    pub last_run: Option<DateTime<Utc>>,
    pub last_status: Option<String>,
    pub last_output: Option<String>,
}

impl CronJob {
    pub fn window_error(&self, now: DateTime<Utc>) -> Option<&'static str> {
        if self.starts_at.zip(self.ends_at).is_some_and(|(start, end)| start >= end) {
            return Some("Invalid execution window: starts_at must be before ends_at");
        }
        if self.starts_at.is_some_and(|start| now < start) {
            return Some("Execution window has not started");
        }
        if self.ends_at.is_some_and(|end| now >= end) {
            return Some("Execution window has ended; edit the window before running again");
        }
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CronRun {
    pub id: i64,
    pub job_id: String,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
    pub status: String,
    pub output: Option<String>,
    pub duration_ms: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CronJobPatch {
    #[serde(
        default,
        deserialize_with = "deserialize_nullable_patch",
        skip_serializing_if = "Option::is_none"
    )]
    pub starts_at: Option<Option<DateTime<Utc>>>,
    #[serde(
        default,
        deserialize_with = "deserialize_nullable_patch",
        skip_serializing_if = "Option::is_none"
    )]
    pub ends_at: Option<Option<DateTime<Utc>>>,
    pub job_type: Option<JobType>,
    pub schedule: Option<Schedule>,
    pub command: Option<String>,
    pub prompt: Option<String>,
    pub name: Option<String>,
    pub enabled: Option<bool>,
    pub delivery: Option<DeliveryConfig>,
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
    pub session_target: Option<SessionTarget>,
    pub delete_after_run: Option<bool>,
    pub agent: Option<String>,
    pub acp_agent: Option<String>,
    pub project_path: Option<String>,
    pub wake: Option<bool>,
    pub fallbacks: Option<Vec<String>>,
    pub full_access: Option<bool>,
}

fn deserialize_nullable_patch<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
