use serde::{Deserialize, Serialize};
pub use tool_context::approval::{ApprovalRequest, ApprovalResponse};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalLogEntry {
    pub timestamp: String,
    pub tool_name: String,
    pub arguments_summary: String,
    pub decision: ApprovalResponse,
    pub channel: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingNonCliApprovalRequest {
    pub request_id: String,
    pub tool_name: String,
    pub arguments: serde_json::Value,
    pub message_id: Option<String>,
    pub call_id: Option<String>,
    pub requested_by: String,
    pub requested_channel: String,
    pub requested_reply_target: String,
    pub reason: Option<String>,
    pub created_at: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingApprovalError {
    NotFound,
    Expired,
    RequesterMismatch,
}
