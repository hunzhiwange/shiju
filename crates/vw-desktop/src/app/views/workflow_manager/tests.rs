use super::*;
use desktop_task_model::workflow::{
    TaskWorkflowRegistry, default_task_workflow, task_workflow_snapshot_for_gateway,
};
use vw_api_acp_model::acp_model_source::AcpModelSource;
use vw_api_acp_model::native_options::{
    AcpNativeAddress, AcpNativeEntry, AcpNativeSelection, AcpNativeValue,
};
use vw_api_task::TaskPoolWorkflowStepHandoffDto as Handoff;
use vw_api_task_lifecycle::step_workflow::StepAgentExecutionOptions;

#[test]
fn acp_native_22_project_update_requires_exact_native_readback() {
    let preset = TaskWorkflowRegistry::new()
        .workflow_by_id(default_task_workflow().id)
        .unwrap();
    let mut snapshot = task_workflow_snapshot_for_gateway(&preset);
    let request = AgentSchedulerUpdateWorkflowHandoffRequest {
        status_key: snapshot.initial_status_key.clone(),
        expected_workflow: Some(snapshot.clone()),
        handoff: Handoff::Agent {
            agent_id: "worker".into(),
            instructions: "Review".into(),
            completion_status_key: None,
            return_status_key: None,
            execution: Some(StepAgentExecutionOptions {
                acp_model_source: Some(AcpModelSource::CliLocal),
                acp_native_selection: Some(AcpNativeSelection {
                    backend: "codex".into(),
                    values: vec![
                        AcpNativeEntry {
                            address: AcpNativeAddress::Model,
                            value: AcpNativeValue::Select("原生/模型 A".into()),
                        },
                        AcpNativeEntry {
                            address: AcpNativeAddress::Config("effort".into()),
                            value: AcpNativeValue::Select("high".into()),
                        },
                    ],
                }),
                skill_ids: Some(vec!["review".into()]),
                ..Default::default()
            }),
        },
    };
    let wire = serde_json::to_vec(&request).unwrap();
    let decoded: AgentSchedulerUpdateWorkflowHandoffRequest = serde_json::from_slice(&wire).unwrap();
    assert_eq!(request, decoded);
    let index = snapshot.steps.iter().position(|s| s.status_key == request.status_key).unwrap();
    snapshot.steps[index].handoff = decoded.handoff;
    assert!(confirms_handoff(&snapshot, &request));
    let Handoff::Agent { execution: Some(options), .. } = &mut snapshot.steps[index].handoff
    else { panic!() };
    options.acp_native_selection.as_mut().unwrap().values.pop();
    assert!(!confirms_handoff(&snapshot, &request));
}
