use super::*;
use serde_json::json;

fn content_workflow() -> (StepWorkflow, Vec<WorkflowStatus>) {
    let statuses = [
        ("draft", WorkflowStatusCategory::Unstarted),
        ("editing", WorkflowStatusCategory::Started),
        ("published", WorkflowStatusCategory::Done),
    ]
    .into_iter()
    .map(|(key, category)| WorkflowStatus {
        key: key.into(),
        label: key.into(),
        category,
        enabled: true,
    })
    .collect();
    let workflow = StepWorkflow {
        id: "content".into(),
        label: "Content".into(),
        initial_status_key: "draft".into(),
        steps: vec![
            WorkflowStep { status_key: "draft".into(), handoff: WorkflowStepHandoff::KeepAssignee },
            WorkflowStep {
                status_key: "editing".into(),
                handoff: WorkflowStepHandoff::Agent {
                    agent_id: "editor".into(),
                    instructions: "Review the draft".into(),
                    completion_status_key: None,
                    return_status_key: Some("draft".into()),
                    execution: None,
                },
            },
            WorkflowStep {
                status_key: "published".into(),
                handoff: WorkflowStepHandoff::KeepAssignee,
            },
        ],
    };
    (workflow, statuses)
}

#[test]
fn workflow_steps_round_trip_with_a_default_completion_target() {
    let (workflow, statuses) = content_workflow();
    let payload = serde_json::to_value(&workflow).unwrap();
    let restored: StepWorkflow = serde_json::from_value(payload).unwrap();
    assert_eq!(restored, workflow);
    restored.validate(&statuses).unwrap();
    assert_eq!(restored.completion_status_key("editing"), Some("published"));
    assert_eq!(restored.completion_status_key("draft"), None);
}

#[test]
fn workflow_steps_reject_self_references_and_terminal_handoffs() {
    let (mut workflow, statuses) = content_workflow();
    let WorkflowStepHandoff::Agent { return_status_key, .. } = &mut workflow.steps[1].handoff
    else {
        panic!("fixture must include an agent step");
    };
    *return_status_key = Some("editing".into());
    assert!(workflow.validate(&statuses).unwrap_err().contains("invalid target: editing"));

    let (mut workflow, statuses) = content_workflow();
    workflow.steps[2].handoff = WorkflowStepHandoff::Member { member_id: "alice".into() };
    assert!(workflow.validate(&statuses).unwrap_err().contains("terminal workflow status"));
}

#[test]
fn workflow_steps_require_the_new_configuration_shape() {
    let legacy_workflow = serde_json::json!({
        "id": "content",
        "label": "Content",
        "statuses": [{"key": "draft", "label": "Draft", "role": "backlog"}],
    });
    assert!(serde_json::from_value::<StepWorkflow>(legacy_workflow).is_err());
}

#[test]
fn handoff_execution_contract_defaults() {
    let (workflow, statuses) = content_workflow();
    let legacy = serde_json::to_value(&workflow).unwrap();
    let decoded: StepWorkflow = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(decoded, workflow);
    assert!(matches!(decoded.steps[1].handoff, WorkflowStepHandoff::Agent { execution: None, .. }));
    decoded.validate(&statuses).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), legacy);

    let mut with_defaults = legacy;
    with_defaults["steps"][1]["handoff"]["execution"] = json!({});
    let decoded: StepWorkflow = serde_json::from_value(with_defaults.clone()).unwrap();
    assert!(matches!(&decoded.steps[1].handoff, WorkflowStepHandoff::Agent {
        execution: Some(execution),
        ..
    } if execution == &StepAgentExecutionOptions::default()));
    decoded.validate(&statuses).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), with_defaults);
}

#[test]
fn handoff_execution_contract_rejects_invalid_options() {
    let (workflow, statuses) = content_workflow();
    let mut payload = serde_json::to_value(workflow).unwrap();
    for (execution, error) in [
        (json!({"model": "bare-model"}), "complete connection/model"),
        (json!({"model": "provider//model"}), "complete connection/model"),
        (
            json!({"acp_model_source": "cli_local", "model": "provider/model"}),
            "cli_local cannot specify",
        ),
        (json!({"tool_ids": [""]}), "tool_ids"),
        (json!({"skill_ids": [" invalid"]}), "skill_ids"),
        (json!({"mcp_tool_ids": ["tool\nname"]}), "mcp_tool_ids"),
    ] {
        payload["steps"][1]["handoff"]["execution"] = execution;
        let decoded: StepWorkflow = serde_json::from_value(payload.clone()).unwrap();
        assert!(decoded.validate(&statuses).unwrap_err().contains(error));
    }

    for execution in [json!({"unknown": true}), json!({"tool_ids": ""})] {
        payload["steps"][1]["handoff"]["execution"] = execution;
        assert!(serde_json::from_value::<StepWorkflow>(payload.clone()).is_err());
    }
    payload["steps"][0]["handoff"] =
        json!({"kind": "member", "member_id": "alice", "execution": {}});
    payload["steps"][1]["handoff"]["execution"] = json!({});
    assert!(serde_json::from_value::<StepWorkflow>(payload).is_err());
}

#[test]
fn acp_native_07_step_requires_explicit_source_and_preserves_resources() {
    let (workflow, statuses) = content_workflow();
    let mut wire = serde_json::to_value(workflow).unwrap();
    wire["steps"][1]["handoff"]["execution"] = json!({
        "acp_model_source":"cli_local",
        "acp_native_selection":{"backend":"test","values":[
            {"address":"model","value":"vendor/模型 A"},
            {"address":{"config":"thinking"},"value":false}
        ]},
        "tool_ids":["read"],"skill_ids":["plan"],"mcp_tool_ids":["lookup"]
    });
    let step: StepWorkflow = serde_json::from_value(wire.clone()).unwrap();
    step.validate(&statuses).unwrap();
    assert_eq!(serde_json::to_value(step).unwrap(), wire);
    for change in [
        json!({"acp_model_source":null}),
        json!({"acp_model_source":"session_model"}),
        json!({"model":"client/model"}),
        json!({"reasoning_effort":"high"}),
    ] {
        let mut invalid = wire.clone();
        invalid["steps"][1]["handoff"]["execution"]
            .as_object_mut()
            .unwrap()
            .extend(change.as_object().unwrap().clone());
        let step: StepWorkflow = serde_json::from_value(invalid).unwrap();
        assert!(step.validate(&statuses).is_err());
    }
}
