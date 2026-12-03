use super::requires_aionrs_text_replay;
use crate::acp::{
    content::build_request_content, options::AcpReplayStrategy, replay::build_request_prompt,
};
use serde_json::json;
use vw_api_acp_model::acp_model_source::AcpModelSource;

#[test]
fn acp_linux_aionrs_replay_requires_the_current_managed_model_profile() {
    assert_eq!(
        requires_aionrs_text_replay("aionrs", AcpModelSource::SessionModel, true),
        crate::acp::model_source::LINUX_GNU
    );
    assert!(!requires_aionrs_text_replay("aionrs", AcpModelSource::CliLocal, true));
    assert!(!requires_aionrs_text_replay("aionrs", AcpModelSource::SessionModel, false));
    assert!(!requires_aionrs_text_replay("auggie", AcpModelSource::SessionModel, true));
}

#[test]
fn acp_linux_aionrs_replay_keeps_old_tools_as_text_with_current_selection() {
    let messages = json!([
        {"role":"system", "content":"CURRENT_SELECTION_ONLY: reviewed-graph-new"},
        {"role":"user", "content":"previous request"},
        {"role":"assistant", "content":"previous answer", "tool_calls":[{
            "id":"executed-before", "type":"function",
            "function":{"name":"Write", "arguments":"{\"path\":\"already-written\"}"}}]},
        {"role":"tool", "tool_call_id":"executed-before", "content":"already executed and approved once"},
        {"role":"user", "content":"CURRENT_REQUEST"}
    ]);
    let blocks =
        build_request_content(&messages, true, AcpReplayStrategy::Full, 20, build_request_prompt)
            .unwrap();
    let value = serde_json::to_value(blocks).unwrap();
    let rows = value.as_array().unwrap();
    assert!(rows.iter().all(|row| row["type"] == "text" && row.get("tool_calls").is_none()));
    let text = rows[0]["text"].as_str().unwrap();
    assert!(text.contains("CURRENT_SELECTION_ONLY: reviewed-graph-new"));
    assert!(text.contains("Historical tool calls (already executed)"));
    assert!(text.contains("Historical tool result for \"executed-before\""));
    assert!(text.contains("previous answer") && text.contains("CURRENT_REQUEST"));
}

#[test]
fn acp_linux_aionrs_replay_after_cancel_excludes_current_partial_output() {
    let messages = json!([
        {"role":"user", "content":"cancelled historical request"},
        {"role":"assistant", "content":"historical partial output"},
        {"role":"tool", "tool_call_id":"denied-old-call", "content":"cancelled; no execution"},
        {"role":"user", "content":"retry with current permissions"},
        {"role":"assistant", "content":"CURRENT_UNCOMMITTED_PARTIAL"}
    ]);
    let prompt = build_request_prompt(&messages, true, AcpReplayStrategy::Full, 20);
    assert!(prompt.contains("historical partial output"));
    assert!(prompt.contains("cancelled; no execution"));
    assert!(prompt.contains("retry with current permissions"));
    assert!(!prompt.contains("CURRENT_UNCOMMITTED_PARTIAL"));
}
