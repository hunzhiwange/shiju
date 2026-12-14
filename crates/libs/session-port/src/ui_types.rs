pub use session_ui_types::*;

pub use vw_api_chat_identity::SessionAgentIdentity;

pub fn decode_ui_session(value: serde_json::Value) -> anyhow::Result<ChatSession> {
    anyhow::ensure!(value.get("agent_binding").is_none(), "agent_binding is server-owned");
    Ok(serde_json::from_value(value)?)
}
