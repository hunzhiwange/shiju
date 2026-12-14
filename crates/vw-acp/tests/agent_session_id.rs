use serde_json::json;
use vw_acp::{AGENT_SESSION_ID_META_KEYS, extract_agent_session_id, normalize_agent_session_id};

#[test]
fn normalize_agent_session_id_trims_and_validates_strings() {
    assert_eq!(
        normalize_agent_session_id(&json!("  session-123  ")),
        Some("session-123".to_string())
    );
    assert_eq!(normalize_agent_session_id(&json!("   ")), None);
    assert_eq!(normalize_agent_session_id(&json!(123)), None);
}

#[test]
fn extract_agent_session_id_prefers_agent_session_id_then_session_id() {
    let preferred = json!({
        "agentSessionId": " agent-session ",
        "sessionId": "fallback-session"
    });
    let fallback = json!({
        "sessionId": " fallback-session "
    });
    let invalid = json!({
        "sessionId": ""
    });

    assert_eq!(extract_agent_session_id(&preferred), Some("agent-session".to_string()));
    assert_eq!(extract_agent_session_id(&fallback), Some("fallback-session".to_string()));
    assert_eq!(extract_agent_session_id(&invalid), None);
    assert_eq!(AGENT_SESSION_ID_META_KEYS, &["agentSessionId", "sessionId"]);
}
