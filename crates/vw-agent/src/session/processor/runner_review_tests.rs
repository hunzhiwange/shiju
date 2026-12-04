use super::{Request, StreamEvent, run_in_project};
use serde_json::json;

#[test]
fn linux_auggie_review_preflight_blocks_model_discovery_without_turn_context() {
    let request = Request {
        stream: 0,
        session: "review-preflight-session".into(),
        query: "read the selected service".into(),
        root: None,
        model: Some("fixture/fixture".into()),
        reliability: Default::default(),
        options: json!({
            "agent": "fixture-auggie",
            "acp_agent": "auggie",
            "acp_test": true,
            "acp_model_source": "session_model"
        }),
        approval: None,
        channel_name: Some("desktop".into()),
        non_cli_approval_context: None,
        assistant_message_id: None,
        history: Vec::new(),
        persist_app_session_artifacts: false,
        app_session_scope: None,
        abort_token: None,
        session_tools: Default::default(),
        session_skills: Default::default(),
    };
    let (send, events) = std::sync::mpsc::channel();
    run_in_project(request, None, move |event| send.send(event).is_ok());
    assert!(matches!(
        events.try_recv().unwrap(),
        StreamEvent::Error(message) if message == "acp: Auggie Linux requires an authenticated workspace turn"
    ));
    assert!(events.try_recv().is_err());
}
