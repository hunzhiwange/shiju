#![allow(unused_imports, dead_code)]

use crate::{
    AgentCapabilityDto, AgentCapabilityKindDto, AgentEventDto, AgentEventKindDto,
    AgentOutboxMessageDto, AgentOutboxMessageStatusDto, AgentResourceLeaseDto,
    AgentResourceLeaseStatusDto, AgentRunDto, AgentRunStatusDto, AgentSchedulerBulkCommandRequest,
    AgentSchedulerBulkCommandResponse, AgentSchedulerCommandKindDto,
    AgentSchedulerCommandPayloadDto, AgentSchedulerCommandRequest, AgentSchedulerCommandResponse,
    AgentSchedulerCreateTaskRequest, AgentSchedulerCreateTaskResponse,
    AgentSchedulerLegacyImportRequest,
    AgentSchedulerLegacyImportResponse, AgentSchedulerLegacyTaskImportDto,
    AgentSchedulerMoveTaskPayloadDto, AgentSchedulerOutboxDrainRequest,
    AgentSchedulerOutboxDrainResponse, AgentSchedulerReplaceTaskGraphRequest, AgentSchedulerScope,
    AgentSchedulerTaskArtifactDto, AgentSchedulerTaskArtifactsResponse,
    AgentSchedulerTaskBoardEventDto, AgentSchedulerTaskBoardEventsResponse,
    AgentSchedulerTaskBoardSnapshotReadModelDto, AgentSchedulerTaskBoardStatusResponse,
    AgentSchedulerTaskBoardTaskDto, AgentSchedulerTaskBoardTaskReadModelDto,
    AgentSchedulerTaskBoardWorkflowResponse, AgentSchedulerTaskGraphEdgeDto,
    AgentSchedulerTaskGraphReadinessDto, AgentSchedulerTaskGraphResponse,
    AgentSchedulerTaskGraphTaskDto, AgentSchedulerTaskLogDto, AgentSchedulerTaskLogsResponse,
    AgentSchedulerTaskMetadataPatchDto, AgentSchedulerTaskMetadataUpdateRequest,
    AgentSchedulerTaskMetadataUpdateResponse, AgentSchedulerWakeRequest,
    AgentSchedulerWakeResponse, AgentSchedulerWorkspaceContextDto, AgentTaskDto, AgentTaskKindDto,
    AgentTaskStatusDto, TaskDependencyNodeDto,
};
use vw_api_chat_identity::ReasoningEffortDto;
use vw_api_transport::common::TimestampMs;
use vw_api_transport::id::{
    CompanyId, DEFAULT_COMPANY_ID, DEFAULT_PLATFORM_ID, PlatformId, ProjectId, ProjectScope,
    TenantScope,
};
use vw_api_task::{
    TaskPoolWorkflowSnapshotDto, TaskPoolWorkflowStatusDto,
};
use serde_json::json;

#[test]
fn agent_scheduler_task_graph_contract_roundtrips_success_dependencies_and_readiness() {
    let edge = AgentSchedulerTaskGraphEdgeDto {
        predecessor_task_id: "task/prepare".to_string(),
        successor_task_id: "task/review".to_string(),
    };
    let replace_request = AgentSchedulerReplaceTaskGraphRequest { edges: vec![edge.clone()] };
    let snapshot = AgentSchedulerTaskGraphResponse {
        project_id: "project/one".into(),
        edges: vec![edge],
        tasks: vec![AgentSchedulerTaskGraphTaskDto {
            task_id: "task/review".to_string(),
            status: AgentTaskStatusDto::Queued,
            readiness: AgentSchedulerTaskGraphReadinessDto::BlockedByDependency,
            waiting_task_ids: vec!["task/approve".to_string()],
            blocking_task_ids: vec!["task/prepare".to_string()],
        }],
    };

    let replace_json = serde_json::to_value(&replace_request).expect("serialize graph replace");
    assert_eq!(replace_json["edges"][0]["predecessor_task_id"], "task/prepare");
    assert_eq!(replace_json["edges"][0]["successor_task_id"], "task/review");
    assert_eq!(
        serde_json::from_value::<AgentSchedulerReplaceTaskGraphRequest>(replace_json)
            .expect("decode graph replace"),
        replace_request
    );

    let snapshot_json = serde_json::to_value(&snapshot).expect("serialize graph snapshot");
    assert_eq!(snapshot_json["tasks"][0]["status"], "queued");
    assert_eq!(snapshot_json["tasks"][0]["readiness"], "blocked_by_dependency");
    assert_eq!(snapshot_json["tasks"][0]["waiting_task_ids"][0], "task/approve");
    assert_eq!(snapshot_json["tasks"][0]["blocking_task_ids"][0], "task/prepare");
    assert_eq!(
        serde_json::from_value::<AgentSchedulerTaskGraphResponse>(snapshot_json)
            .expect("decode graph snapshot"),
        snapshot
    );
}

#[test]
fn task_reasoning_effort_dto_roundtrips() {
    for effort in [
        None,
        Some(ReasoningEffortDto::None),
        Some(ReasoningEffortDto::High),
        Some(ReasoningEffortDto::Xhigh),
        Some(ReasoningEffortDto::Max),
    ] {
        let patch =
            AgentSchedulerTaskMetadataPatchDto { reasoning_effort: effort, ..Default::default() };
        let encoded = serde_json::to_value(&patch).expect("serialize task metadata patch");
        assert_eq!(
            encoded.get("reasoning_effort").cloned(),
            effort.map(|value| serde_json::to_value(value).expect("serialize effort"))
        );
        let decoded: AgentSchedulerTaskMetadataPatchDto =
            serde_json::from_value(encoded).expect("deserialize task metadata patch");
        assert_eq!(decoded.reasoning_effort, effort);
    }

    let legacy: AgentSchedulerLegacyTaskImportDto = serde_json::from_value(json!({
        "task_id": "legacy-task",
        "title": "Legacy task",
        "created_at_ms": 1,
        "reasoning_effort": "high"
    }))
    .expect("deserialize legacy task reasoning effort");
    assert_eq!(legacy.reasoning_effort, Some(ReasoningEffortDto::High));

    let old: AgentSchedulerLegacyTaskImportDto = serde_json::from_value(json!({
        "task_id": "old-task",
        "title": "Old task",
        "created_at_ms": 1
    }))
    .expect("old task without reasoning_effort remains compatible");
    assert_eq!(old.reasoning_effort, None);

    let error = serde_json::from_value::<AgentSchedulerLegacyTaskImportDto>(json!({
        "task_id": "invalid-task",
        "title": "Invalid task",
        "created_at_ms": 1,
        "reasoning_effort": "extreme"
    }))
    .expect_err("invalid reasoning_effort must be rejected");
    assert!(error.to_string().contains("reasoning_effort"));
}

#[test]
fn tenant_and_project_scopes_require_non_empty_ids() {
    assert!(PlatformId::new(" ").is_err());
    assert!(CompanyId::new("\t").is_err());
    assert!(TenantScope::new("", "company-a").is_err());
    assert!(TenantScope::new("platform-a", "\n").is_err());

    let tenant = TenantScope::new("platform-a", "company-a").expect("valid tenant scope");
    assert_eq!(tenant.platform_id().as_ref(), "platform-a");
    assert_eq!(tenant.company_id().as_ref(), "company-a");

    assert!(ProjectScope::new(tenant.clone(), ProjectId::from(" ")).is_err());
    let project = ProjectScope::new(tenant.clone(), ProjectId::from("project-a"))
        .expect("valid project scope");
    assert_eq!(project.tenant_scope(), &tenant);
    assert_eq!(project.project_id().as_ref(), "project-a");

    let scheduler = AgentSchedulerScope::new(project.clone());
    assert_eq!(scheduler.project_scope(), &project);
    let encoded = serde_json::to_value(&scheduler).expect("serialize scheduler scope");
    assert_eq!(encoded["platform_id"], "platform-a");
    assert_eq!(encoded["company_id"], "company-a");
    assert_eq!(encoded["project_id"], "project-a");

    let local = AgentSchedulerScope::for_default_tenant(ProjectId::from("project-local"))
        .expect("valid local scheduler scope");
    assert_eq!(local.project_scope().platform_id().as_ref(), DEFAULT_PLATFORM_ID);
    assert_eq!(local.project_scope().company_id().as_ref(), DEFAULT_COMPANY_ID);
}

#[test]
fn task_pool_workspace_serializes_without_git_metadata() {
    let value = serde_json::json!({"path": "/registered/project"});
    let workspace: crate::AgentSchedulerWorkspaceContextDto =
        serde_json::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(workspace).unwrap(), value);
}
#[test]
fn create_details_no_longer_accepts_execution_agent() {
    assert!(serde_json::from_value::<crate::AgentSchedulerTaskBoardCreateDetailsDto>(
        serde_json::json!({"execution_agent": {"agent": "main"}}),
    ).is_err());
}

fn native_selection_07() -> serde_json::Value {
    serde_json::json!({"backend":"test","values":[
        {"address":"model","value":"vendor/模型 A"},
        {"address":{"config":"thinking"},"value":false},
        {"address":{"config":"effort"},"value":"vendor-ultra"}
    ]})
}

#[test]
fn acp_native_07_metadata_patch_distinguishes_missing_null_and_replacement() {
    for (wire, expected) in [
        (json!({}), None),
        (json!({"acp_native_selection":null}), Some(None)),
        (
            json!({"acp_native_selection":native_selection_07()}),
            Some(Some(serde_json::from_value::<crate::AcpNativeSelection>(native_selection_07()).unwrap())),
        ),
    ] {
        let patch: AgentSchedulerTaskMetadataPatchDto =
            serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(patch.acp_native_selection, expected);
        assert_eq!(serde_json::to_value(patch).unwrap(), wire);
    }
}

#[test]
fn acp_native_07_draft_and_reply_are_independent() {
    let draft: crate::AgentSchedulerTaskCreationDraftRequest = serde_json::from_value(json!({
        "text":"draft","agent_id":"profile","model_source":"cli_local",
        "acp_native_selection":native_selection_07()
    }))
    .unwrap();
    let mut reply: crate::AgentSchedulerTaskReplyOptions = serde_json::from_value(json!({
        "acp_model_source":"cli_local","acp_native_selection":native_selection_07(),
        "skill_ids":["plan"]
    }))
    .unwrap();
    draft.validate_native_selection().unwrap();
    reply.validate_native_selection().unwrap();
    assert_eq!(
        serde_json::to_value(&draft).unwrap()["acp_native_selection"],
        native_selection_07()
    );
    assert_eq!(
        serde_json::to_value(&reply).unwrap()["acp_native_selection"],
        native_selection_07()
    );
    reply.model = Some("client/model".into());
    assert!(reply.validate_native_selection().is_err());
    let mut changed = draft.clone();
    changed.model_source = Default::default();
    assert!(changed.validate_native_selection().is_err());
    assert!(
        serde_json::from_value::<crate::AgentSchedulerTaskCreationDraft>(json!({
            "title":"title","description":"body","acp_native_selection":native_selection_07()
        }))
        .is_err()
    );
    assert!(
        serde_json::from_value::<crate::AgentSchedulerTaskReplyOptions>(
            json!({"reasoning_effort":"vendor-ultra"})
        )
        .is_err()
    );
}

#[test]
fn acp_native_07_task_create_read_and_import_roundtrip() {
    let native = native_selection_07();
    let create: AgentSchedulerCreateTaskRequest = serde_json::from_value(json!({
        "task_id":"work","title":"work","kind":"finite","spec_uri":"spec","meta_uri":"meta",
        "created_at_ms":1,"metadata":{"model":"acp://native","acp_agent":"test"},
        "acp_native_selection":native
    }))
    .unwrap();
    assert_eq!(serde_json::to_value(create).unwrap()["acp_native_selection"], native);
    let read: AgentTaskDto = serde_json::from_value(json!({
        "id":"work","title":"work","kind":"finite","status":"queued",
        "created_at_ms":1,"updated_at_ms":2,"acp_native_selection":native
    }))
    .unwrap();
    assert_eq!(serde_json::to_value(read).unwrap()["acp_native_selection"], native);
    let legacy: AgentSchedulerLegacyTaskImportDto = serde_json::from_value(json!({
        "task_id":"work","title":"work","created_at_ms":1,
        "model":"acp://native","acp_agent":"test","acp_native_selection":native
    }))
    .unwrap();
    assert_eq!(serde_json::to_value(legacy).unwrap()["acp_native_selection"], native);
}
