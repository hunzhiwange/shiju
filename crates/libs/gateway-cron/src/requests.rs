use agent_cron::schedule::input::deserialize_window_field;
use serde::Deserialize;
pub use vw_api_acp_model::{acp_model_source::AcpModelSource, native_options::AcpNativeSelection};
use vw_api_chat_identity::ReasoningEffortDto;

use crate::types::deserialize_nullable_patch;

fn reject_retired_task_pool<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<(), D::Error> {
    if Option::<bool>::deserialize(deserializer)? == Some(true) {
        return Err(serde::de::Error::custom(
            "Scheduled tasks can no longer submit to the task pool",
        ));
    }
    Ok(())
}

#[derive(Default, Deserialize)]
pub struct CronAddBody {
    #[serde(default, rename = "task_pool", deserialize_with = "reject_retired_task_pool")]
    pub(crate) _retired_task_pool: (),
    pub timezone: Option<String>,
    pub local_at: Option<String>,
    pub anchor_date: Option<String>,
    pub weekdays: Option<Vec<u32>>,
    pub hour: Option<u32>,
    pub minute: Option<u32>,
    #[serde(default, deserialize_with = "deserialize_window_field")]
    pub starts_at: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_window_field")]
    pub ends_at: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_window_field")]
    pub start_date: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_window_field")]
    pub end_date: Option<Option<String>>,

    #[serde(default)]
    pub name: Option<String>,

    #[serde(default)]
    pub job_type: Option<String>,

    #[serde(default)]
    pub schedule_kind: Option<String>,

    #[serde(default)]
    pub schedule: Option<String>,

    #[serde(default)]
    pub at: Option<String>,

    #[serde(default)]
    pub every_ms: Option<u64>,

    #[serde(default)]
    pub command: Option<String>,

    #[serde(default)]
    pub prompt: Option<String>,

    #[serde(default)]
    pub session_target: Option<String>,

    #[serde(default)]
    pub model: Option<String>,

    pub reasoning_effort: Option<ReasoningEffortDto>,
    pub acp_model_source: Option<AcpModelSource>,
    pub acp_native_selection: Option<AcpNativeSelection>,
    pub tool_ids: Option<Vec<String>>,

    #[serde(default)]
    pub agent: Option<String>,

    #[serde(default)]
    pub acp_agent: Option<String>,

    #[serde(default)]
    pub project_path: Option<String>,

    #[serde(default)]
    pub wake: Option<bool>,

    #[serde(default)]
    pub fallbacks: Option<Vec<String>>,

    #[serde(default)]
    pub full_access: Option<bool>,

    #[serde(default)]
    pub delivery_mode: Option<String>,

    #[serde(default)]
    pub delivery_channel: Option<String>,

    #[serde(default)]
    pub delivery_to: Option<String>,
    #[serde(default)]
    pub delivery_webhook: Option<crate::CronWebhookInput>,

    #[serde(default)]
    pub delivery_best_effort: Option<bool>,

    #[serde(default)]
    pub delete_after_run: Option<bool>,
}

#[derive(Default, Deserialize)]
pub struct CronUpdateBody {
    #[serde(default, rename = "task_pool", deserialize_with = "reject_retired_task_pool")]
    pub(crate) _retired_task_pool: (),
    pub timezone: Option<String>,
    pub local_at: Option<String>,
    pub anchor_date: Option<String>,
    pub weekdays: Option<Vec<u32>>,
    pub hour: Option<u32>,
    pub minute: Option<u32>,
    #[serde(default, deserialize_with = "deserialize_window_field")]
    pub starts_at: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_window_field")]
    pub ends_at: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_window_field")]
    pub start_date: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_window_field")]
    pub end_date: Option<Option<String>>,

    pub name: Option<String>,

    pub job_type: Option<String>,

    pub schedule_kind: Option<String>,

    pub schedule: Option<String>,

    pub at: Option<String>,

    pub every_ms: Option<u64>,

    pub command: Option<String>,

    pub prompt: Option<String>,

    pub session_target: Option<String>,

    pub model: Option<String>,

    #[serde(default, deserialize_with = "deserialize_nullable_patch")]
    pub reasoning_effort: Option<Option<ReasoningEffortDto>>,
    #[serde(default, deserialize_with = "deserialize_nullable_patch")]
    pub acp_model_source: Option<Option<AcpModelSource>>,
    #[serde(default, deserialize_with = "deserialize_nullable_patch")]
    pub acp_native_selection: Option<Option<AcpNativeSelection>>,
    #[serde(default, deserialize_with = "deserialize_nullable_patch")]
    pub tool_ids: Option<Option<Vec<String>>>,

    pub agent: Option<String>,

    pub acp_agent: Option<String>,

    pub project_path: Option<String>,

    pub wake: Option<bool>,

    pub fallbacks: Option<Vec<String>>,

    pub full_access: Option<bool>,

    pub delivery_mode: Option<String>,

    pub delivery_channel: Option<String>,

    pub delivery_to: Option<String>,
    #[serde(default)]
    pub delivery_webhook: Option<crate::CronWebhookInput>,

    pub delivery_best_effort: Option<bool>,

    pub delete_after_run: Option<bool>,

    pub enabled: Option<bool>,
}
