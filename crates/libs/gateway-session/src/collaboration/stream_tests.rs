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

#[test]
fn collab_35_only_explicit_planning_preserves_required_roles() {
    let mut body = request();
    let text = "east review then west implement feature";
    body.messages[0]["content"] = json!(text);
    body.options = None;
    assert!(intent(&body).is_err());
    for mode in [CollaborationMode::Direct, CollaborationMode::Plan] {
        for selection in
            [Some(CollaborationSelection::Keys(vec!["east".into(), "west".into()])), None]
        {
            if selection.is_none() && mode == CollaborationMode::Direct {
                continue;
            }
            let expected = CollaborationIntent { body: text.into(), mode, selection };
            body.set_collaboration(&expected).unwrap();
            assert!(intent(&body).unwrap() == expected);
        }
    }
}

#[test]
fn collab_35_unverified_summary_cannot_claim_acceptance() {
    let text =
        planned_answer("implement feature", false, "All tests passed, ready for trial".into());
    assert!(!text.contains("passed"));
    assert!(text.contains("verification"));
    assert_eq!(planned_answer("实现", true, "验收通过".into()), "验收通过");
}
