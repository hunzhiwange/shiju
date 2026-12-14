use session_port::ui_types as models;
use crate::processor_events as llm;

#[derive(Debug, Clone)]
pub struct LlmStep {
    pub usage: models::TokenUsage,
    pub finish_reason: Option<String>,
    pub reasoning_content: String,
    pub text: String,
    pub tool_calls: Vec<llm::ToolCall>,
    pub full_messages: Vec<serde_json::Value>,
}
