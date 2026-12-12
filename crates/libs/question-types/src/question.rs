use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptionInfo {
    pub label: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    pub question: String,
    pub header: String,
    pub options: Vec<OptionInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multiple: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolMeta {
    #[serde(rename = "messageID")]
    pub message_id: String,
    #[serde(rename = "callID")]
    pub call_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpForm {
    pub server: String,
    pub schema: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_form: Option<McpForm>,
    pub id: String,
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub questions: Vec<Info>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<ToolMeta>,
}

pub type Answer = Vec<String>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reply {
    pub answers: Vec<Answer>,
}

#[derive(Debug, Clone)]
pub struct AskInput {
    pub session_id: String,
    pub questions: Vec<Info>,
    pub tool: Option<ToolMeta>,
}

#[derive(Debug, Clone)]
pub struct ReplyInput {
    pub request_id: String,
    pub answers: Vec<Answer>,
}

#[derive(Debug, Clone)]
pub struct RejectedError;

impl fmt::Display for RejectedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "The user dismissed this question")
    }
}

impl std::error::Error for RejectedError {}

#[cfg(test)]
#[path = "question_tests.rs"]
mod question_tests;
