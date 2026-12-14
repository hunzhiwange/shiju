use serde_json::{Value, json};

use super::GatewayInteractionClient;
use gateway_http::directory_query;

impl GatewayInteractionClient {
    pub async fn auth_set(&self, provider_id: &str, info: &Value) -> Result<bool, String> {
        let provider_id = required_provider_id(provider_id)?;
        self.transport.put_json(&format!("/v1/auth/{}", encode_path_segment(provider_id)), &[], info).await
    }

    pub async fn auth_remove(&self, provider_id: &str) -> Result<bool, String> {
        let provider_id = required_provider_id(provider_id)?;
        self.transport.delete_json(
            &format!("/v1/auth/{}", encode_path_segment(provider_id)),
            &[],
            &Value::Null,
        )
        .await
    }

    pub async fn global_dispose(&self) -> Result<bool, String> {
        self.transport.post_json("/v1/global/dispose", &[], &json!({})).await
    }

    pub async fn instance_dispose(&self, directory: Option<&str>) -> Result<bool, String> {
        self.transport.post_json("/v1/instance/dispose", &directory_query(directory), &json!({})).await
    }
}

fn required_provider_id(provider_id: &str) -> Result<&str, String> {
    let provider_id = provider_id.trim();
    if provider_id.is_empty() {
        return Err("provider id must not be empty".to_string());
    }
    Ok(provider_id)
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
#[path = "control_api_tests.rs"]
mod control_api_tests;
