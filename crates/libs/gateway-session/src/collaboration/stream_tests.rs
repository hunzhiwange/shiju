use super::*;
use vw_api_session::{CollaborationMode, CollaborationSelection};

fn request() -> GatewayChatStreamRequest {
    let mut body = GatewayChatStreamRequest {
        messages: vec![json!({"role":"user","content":"review"})],
        ..Default::default()
    };
    body.set_collaboration(&CollaborationIntent {
        mode: CollaborationMode::Direct,
        selection: Some(CollaborationSelection::Keys(vec!["east".into()])),
        body: "review".into(),
    })
    .unwrap();
    body
}

#[test]
fn collab_27_current_turn_only() {
    let mut body = request();
    assert_eq!(intent(&body).unwrap().body, "review");
    body.messages.push(json!({"role":"user","content":"different"}));
    assert!(intent(&body).is_err());
    body.options = None;
    assert!(intent(&body).is_err());
}

#[test]
fn collab_27_conflicting_modes_and_private_fields() {
    for key in [
        "goal_evaluation",
        "desktop_resume_history_only",
        "disable_tools",
        "employee_target",
        "acp_background",
        "_vw_scheduler_handoff",
        "_vw_knowledge_scope",
        "delegate_trusted_user_selected_skills",
        vw_api_media::MEDIA_WORKFLOW_OPERATION_OPTION,
    ] {
        let mut body = request();
        body.options.as_mut().unwrap()[key] = json!(true);
        assert!(intent(&body).is_err(), "{key}");
    }
}
