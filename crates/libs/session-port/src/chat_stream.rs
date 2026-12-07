//! 服务端聊天流收集结果，不包含收集或执行动作。

#[derive(Debug, Clone)]
pub struct GatewayChatStreamCollected {
    pub output: String,
    pub message_id: Option<String>,
    pub parent_message_id: Option<String>,
}

pub const SCHEDULER_LLM_TIMING_FIELD: &str = "scheduler_llm_timing";

#[derive(Debug, serde::Deserialize, serde::Serialize)]
pub struct SchedulerLlmTiming {
    pub agent: String,
    pub started_at_ms: vw_api_transport::TimestampMs,
    pub elapsed_ms: u64,
}
