use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::GatewayInteractionClient;
use gateway_http::directory_query;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingPermissionToolDto {
    pub message_id: String,
    pub call_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingPermissionRequestDto {
    pub id: String,
    pub session_id: String,
    pub permission: String,
    #[serde(default)]
    pub patterns: Vec<String>,
    #[serde(default)]
    pub metadata: Map<String, Value>,
    #[serde(default)]
    pub always: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<PendingPermissionToolDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PendingPermissionReplyDto {
    Once,
    Always,
    Reject,
}

impl GatewayInteractionClient {
    pub async fn permission_list(
        &self,
        directory: Option<&str>,
    ) -> Result<Vec<PendingPermissionRequestDto>, String> {
        self.transport.get_json("/v1/permission", &directory_query(directory)).await
    }

    pub async fn permission_reply(
        &self,
        request_id: &str,
        reply: PendingPermissionReplyDto,
        directory: Option<&str>,
        message: Option<String>,
    ) -> Result<bool, String> {
        let request_id = required_request_id(request_id)?;
        self.transport.post_json(
            &format!("/v1/permission/{}/reply", encode_path_segment(request_id)),
            &directory_query(directory),
            &serde_json::json!({
                "reply": reply,
                "message": message,
            }),
        )
        .await
    }
}

fn required_request_id(request_id: &str) -> Result<&str, String> {
    let request_id = request_id.trim();
    if request_id.is_empty() {
        return Err("permission request id must not be empty".to_string());
    }
    Ok(request_id)
}

fn encode_path_segment(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(char::from(byte));
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
#[path = "permission_api_tests.rs"]
mod permission_api_tests;
