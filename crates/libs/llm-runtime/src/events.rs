use serde_json::Value;
use model_types::ToolCall;
use message_types as message;
use session_ui_types as models;

#[derive(Debug, Clone)]
pub enum StreamEvent {
    AcpStarted,
    Delta(String),
    ReasoningDelta(String),
    ToolCalls(Vec<ToolCall>),
    RemoteToolUpdate {
        call_id: String,
        name: String,
        is_initial: bool,
        payload: Value,
    },
    Done {
        finish_reason: Option<String>,
        usage: models::TokenUsage,
    },
    Error(message::AssistantError),
    FullMessages(Vec<serde_json::Value>),
}
