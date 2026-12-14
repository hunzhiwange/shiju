#[derive(Debug, Clone)]
pub struct NonCliApprovalPrompt {
    pub request_id: String,
    pub tool_name: String,
    pub arguments: serde_json::Value,
    pub call_id: Option<String>,
    pub sender: String,
    pub channel: String,
    pub reply_target: String,
}

#[derive(Debug, Clone)]
pub struct NonCliApprovalContext {
    pub sender: String,
    pub reply_target: String,
    pub prompt_tx: tokio::sync::mpsc::UnboundedSender<NonCliApprovalPrompt>,
}

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalRequest {
    pub tool_name: String,
    pub arguments: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApprovalResponse {
    Yes,
    No,
    Always,
}
