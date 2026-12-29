use super::{StatusCode, apply_codex_effort};
use serde_json::json;

#[test]
fn codex_effort_preserves_summary_and_leaves_defaults_alone() {
    let mut request = json!({"model": "gpt-6.3-astra"});
    assert!(!apply_codex_effort(&mut request, None).unwrap());
    assert!(request.get("reasoning").is_none());
    assert!(apply_codex_effort(&mut request, Some("max")).unwrap());
    assert_eq!(request["reasoning"], json!({"effort": "max"}));
    request["reasoning"]["summary"] = json!("auto");
    assert!(apply_codex_effort(&mut request, Some("low")).unwrap());
    assert_eq!(request["reasoning"], json!({"effort": "low", "summary": "auto"}));
    assert_eq!(request["model"], "gpt-6.3-astra");
}

#[test]
fn codex_effort_rejects_malformed_reasoning() {
    let mut request = json!({"reasoning": true});
    assert_eq!(apply_codex_effort(&mut request, Some("high")), Err(StatusCode::BAD_REQUEST));
}
