use permission_runtime::next as permission_next;
use model_types as provider;
use message_types as message;
use tool_types as tools;
use session_ui_types as models;
use serde_json::Value;
use std::collections::HashMap;
#[derive(Debug, Clone)]
pub struct AgentInfo {
    pub name: String,
    pub mode: String,
    pub prompt: Option<String>,
    pub top_p: Option<f64>,
    pub options: HashMap<String, Value>,
    pub permission: permission_next::Ruleset,
}

#[derive(Debug, Clone)]
pub struct StreamInput {
    pub user: message::UserInfo,
    pub session_id: String,
    pub model: provider::Model,
    pub agent: AgentInfo,
    pub system: Vec<String>,
    pub abort: Option<tokio::sync::watch::Receiver<bool>>,
    pub messages: Vec<Value>,
    pub small: bool,
    pub tools: HashMap<String, tools::ToolSpec>,
    pub retries: u64,
    pub retry_in_caller: bool,
}

pub use crate::StreamEvent;
pub use crate::Error;
pub use model_types::ToolCall;
#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;

#[derive(Debug, Clone)]
pub enum PromptStreamEvent {
    Delta(String),
    Done(models::TokenUsage),
    Error(String),
}
