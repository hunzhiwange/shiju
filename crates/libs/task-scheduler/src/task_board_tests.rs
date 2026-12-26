use anyhow::Result;
use serde_json::{Value, json};
use vw_api_chat_identity::ReasoningEffortDto;
use vw_api_agent_scheduler::{
    AgentSchedulerLegacyTaskImportDto, AgentSchedulerMoveTaskPayloadDto,
    AgentSchedulerTaskMetadataPatchDto, AgentTaskStatusDto,
};
use vw_api_transport::common::TimestampMs;

use super::domain::TaskId;
use super::state_machine::{AgentTaskKind, AgentTaskStatus};
use super::store::AgentSchedulerStore;
use super::store::tasks::NewAgentTask;
use super::store::tasks::StoredAgentTask;
use super::task_board::{
    AgentTaskBoardService, apply_metadata_patch, new_task_from_legacy_import,
    reasoning_effort_from_metadata, task_board_status_key,
};

fn legacy_import(metadata: Value) -> AgentSchedulerLegacyTaskImportDto {
    AgentSchedulerLegacyTaskImportDto {
        acp_native_selection: None,
        task_id: "task-import".into(),
        title: "Imported task".to_string(),
        status_key: None,
        status: None,
        priority: 3,
        order_no: 4,
        model: String::new(),
        agent: None,
        acp_agent: None,
        reasoning_effort: None,
        prompt: String::new(),
        workflow_id: None,
        metadata,
        created_at_ms: TimestampMs(10),
        updated_at_ms: None,
    }
}

fn stored_task(status: AgentTaskStatus, metadata: Value) -> StoredAgentTask {
    StoredAgentTask {
        id: TaskId::new("task-status").unwrap(),
        title: "Status task".to_string(),
        kind: AgentTaskKind::Finite,
        status,
        spec_uri: "spec.md".to_string(),
        meta_uri: "meta.json".to_string(),
        assigned_to: None,
        team_id: None,
        room_id: None,
        project_room_id: None,
        delegated_to_team: None,
        schedule: None,
        timezone: None,
        next_scheduled_at: None,
        last_executed_at: None,
        dag: Vec::new(),
        metadata,
        created_at_ms: TimestampMs(1),
        updated_at_ms: TimestampMs(2),
    }
}

fn new_board_task(id: &str, status_key: &str, status: AgentTaskStatus) -> Result<NewAgentTask> {
    Ok(NewAgentTask {
        id: TaskId::new(id)?,
        title: format!("Task {id}"),
        kind: AgentTaskKind::Finite,
        status,
        spec_uri: format!("shared/tasks/{id}/spec.md"),
        meta_uri: format!("shared/tasks/{id}/meta.json"),
        assigned_to: None,
        team_id: None,
        room_id: None,
        project_room_id: None,
        delegated_to_team: None,
        schedule: None,
        timezone: None,
        next_scheduled_at: None,
        last_executed_at: None,
        dag: Vec::new(),
        metadata: json!({
            "task_board.status_key": status_key,
            "selected_worktree_path": "/workspace/task",
            "selected_worktree_slot_id": "slot-1",
            "selected_worktree_branch": "feature/task"
        }),
        created_at_ms: TimestampMs(1),
    })
}

#[test]
fn task_reasoning_effort_roundtrips_metadata() -> Result<()> {
    let legacy = AgentSchedulerLegacyTaskImportDto {
        acp_native_selection: None,
        task_id: "task-reasoning".into(),
        title: "Reasoning task".to_string(),
        status_key: None,
        status: None,
        priority: 1,
        order_no: 0,
        model: "auto".to_string(),
        agent: None,
        acp_agent: Some("codex".to_string()),
        reasoning_effort: Some(ReasoningEffortDto::High),
        prompt: "reason carefully".to_string(),
        workflow_id: None,
        metadata: json!({}),
        created_at_ms: TimestampMs(1),
        updated_at_ms: None,
    };
    let imported = new_task_from_legacy_import(legacy, None)?;
    assert!(imported.metadata.get("reasoning_effort").is_none());
    assert_eq!(reasoning_effort_from_metadata(&imported.metadata)?, None);

    let Value::Object(mut metadata) = imported.metadata else {
        panic!("task metadata must be an object");
    };
    apply_metadata_patch(
        &mut metadata,
        AgentSchedulerTaskMetadataPatchDto {
            reasoning_effort: Some(ReasoningEffortDto::Max),
            ..Default::default()
        },
        TimestampMs(2),
    )?;
    assert_eq!(metadata["reasoning_effort"], "max");
    assert_eq!(
        reasoning_effort_from_metadata(&Value::Object(metadata))?,
        Some(ReasoningEffortDto::Max)
    );
    assert_eq!(reasoning_effort_from_metadata(&json!({}))?, None);
    assert_eq!(reasoning_effort_from_metadata(&json!({"reasoning_effort": null}))?, None);
    Ok(())
}

#[test]
fn metadata_patch_trims_fields_merges_metadata_and_removes_keys() -> Result<()> {
    let Value::Object(mut metadata) = json!({"remove_me": true, "preserved": 1}) else {
        unreachable!();
    };

    apply_metadata_patch(
        &mut metadata,
        AgentSchedulerTaskMetadataPatchDto {
            status_key: Some("  completed  ".to_string()),
            priority: Some(8),
            order_no: Some(-2),
            model: Some("  model-a  ".to_string()),
            metadata_merge: Some(json!({"merged": "value"})),
            metadata_remove_keys: vec!["remove_me".to_string()],
            ..Default::default()
        },
        TimestampMs(2),
    )?;

    assert_eq!(metadata["task_board.status_key"], "completed");
    assert_eq!(metadata["priority"], 8);
    assert_eq!(metadata["order_no"], -2);
    assert_eq!(metadata["model"], "model-a");
    assert_eq!(metadata["merged"], "value");
    assert_eq!(metadata["preserved"], 1);
    assert!(!metadata.contains_key("remove_me"));
    Ok(())
}

#[test]
fn metadata_patch_rejects_blank_text_and_non_object_merge() {
    let mut metadata = serde_json::Map::new();
    let blank = apply_metadata_patch(
        &mut metadata,
        AgentSchedulerTaskMetadataPatchDto { model: Some("   ".to_string()), ..Default::default() },
        TimestampMs(2),
    )
    .expect_err("blank model should be rejected");
    assert!(blank.to_string().contains("model must not be empty"));

    let non_object = apply_metadata_patch(
        &mut metadata,
        AgentSchedulerTaskMetadataPatchDto {
            metadata_merge: Some(json!(["not", "an", "object"])),
            ..Default::default()
        },
        TimestampMs(2),
    )
    .expect_err("non-object merge should be rejected");
    assert!(non_object.to_string().contains("metadata_merge must be a JSON object"));
}

#[test]
fn legacy_import_applies_defaults_and_explicit_status() -> Result<()> {
    let mut legacy = legacy_import(json!({"custom": true}));
    legacy.status = Some(AgentTaskStatusDto::Paused);
    legacy.updated_at_ms = Some(TimestampMs(20));

    let imported = new_task_from_legacy_import(legacy, None)?;

    assert_eq!(imported.status, AgentTaskStatus::Paused);
    assert!(imported.metadata.get("model").is_none());
    assert_eq!(imported.metadata["priority"], 3);
    assert_eq!(imported.metadata["order_no"], 4);
    assert_eq!(imported.metadata["custom"], true);
    assert_eq!(imported.metadata["task_board.legacy_updated_at_ms"], 20);
    assert!(imported.metadata.get("prompt").is_none());
    Ok(())
}

#[test]
fn legacy_import_rejects_invalid_metadata_and_blank_title() {
    let invalid_metadata = new_task_from_legacy_import(legacy_import(json!("invalid")), None)
        .expect_err("scalar metadata should be rejected");
    assert!(invalid_metadata.to_string().contains("task metadata must be a JSON object"));

    let mut blank_title = legacy_import(Value::Null);
    blank_title.title = " \n ".to_string();
    let error =
        new_task_from_legacy_import(blank_title, None).expect_err("blank title should be rejected");
    assert!(error.to_string().contains("task title must not be empty"));
}

#[test]
fn task_board_status_key_uses_control_map_and_legacy_fallbacks() {
    let control = stored_task(
        AgentTaskStatus::Assigned,
        json!({
            "task_board.status_key": "planning",
            "task_board.status_key_map": {"queued": "ready_for_agent"}
        }),
    );
    assert_eq!(task_board_status_key(&control), "ready_for_agent");

    let submitted = stored_task(AgentTaskStatus::Submitted, json!({}));
    assert_eq!(task_board_status_key(&submitted), "code_complete");

    let blank_explicit =
        stored_task(AgentTaskStatus::Completed, json!({"task_board.status_key": "   "}));
    assert_eq!(task_board_status_key(&blank_explicit), "completed");
}

#[test]
fn reasoning_effort_metadata_rejects_unknown_value() {
    let error = reasoning_effort_from_metadata(&json!({"reasoning_effort": "turbo"}))
        .expect_err("unknown effort should be rejected");

    assert!(error.to_string().contains("invalid task metadata field reasoning_effort"));
}

#[test]
fn task_module_changes_preserve_existing_assignments_and_reject_unavailable_modules() -> Result<()> {
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskLabelDto, AgentSchedulerTaskModuleDto, TASK_LABEL_IDS_METADATA_KEY,
        TASK_MODULE_IDS_METADATA_KEY,
    };

    let temp = tempfile::tempdir()?;
    let store = AgentSchedulerStore::new();
    store.initialize_project(temp.path())?;
    let service = AgentTaskBoardService::new(&store);
    let mut task = new_board_task("task-modules", "pending", AgentTaskStatus::Queued)?;
    let task_id = task.id.clone();
    let definition = |id: &str| AgentSchedulerTaskLabelDto {
        id: id.to_owned(),
        name: id.to_owned(),
        color: "#14B8A6".to_owned(),
        description: String::new(),
        archived: false,
    };
    store.edit_task_labels(temp.path(), |labels| {
        labels.push(definition("bug"));
        Ok(())
    })?;
    store.edit_task_modules(temp.path(), |modules| {
        modules.extend(["backend", "frontend"].map(|id| AgentSchedulerTaskModuleDto {
            definition: definition(id),
            owner: None,
        }));
        Ok(())
    })?;
    task.metadata[TASK_LABEL_IDS_METADATA_KEY] = json!(["bug"]);
    task.metadata[TASK_MODULE_IDS_METADATA_KEY] = json!(["backend"]);
    store.create_task(temp.path(), task)?;
    let change = |id: &str, selected: bool, now| {
        service.update_metadata(
            temp.path(),
            &task_id,
            AgentSchedulerTaskMetadataPatchDto {
                module_changes: [(id.to_owned(), selected)].into(),
                ..Default::default()
            },
            None,
            TimestampMs(now),
        )
    };
    change("frontend", true, 2)?;
    change("frontend", true, 3)?;
    assert!(change("other-project-module", true, 4).is_err());
    let stored = store.load_task(temp.path(), &task_id)?.expect("stored task");
    assert_eq!(stored.metadata[TASK_MODULE_IDS_METADATA_KEY], json!(["backend", "frontend"]));
    assert_eq!(stored.metadata[TASK_LABEL_IDS_METADATA_KEY], json!(["bug"]));

    store.edit_task_modules(temp.path(), |modules| {
        let backend = modules.iter_mut().find(|module| module.definition.id == "backend").unwrap();
        backend.definition.archived = true;
        Ok(())
    })?;
    change("backend", false, 5)?;
    assert!(change("backend", true, 6).is_err());
    let stored = store.load_task(temp.path(), &task_id)?.expect("stored task");
    assert_eq!(stored.metadata[TASK_MODULE_IDS_METADATA_KEY], json!(["frontend"]));
    Ok(())
}

#[test]
fn task_board_service_moves_archives_soft_deletes_and_restores_tasks() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let store = AgentSchedulerStore::new();
    store.initialize_project(temp.path())?;
    let service = AgentTaskBoardService::new(&store);
    let task_id = TaskId::new("task-service-flow")?;
    store.create_task(
        temp.path(),
        new_board_task(task_id.as_str(), "pending", AgentTaskStatus::Queued)?,
    )?;

    let moved = service
        .move_task(
            temp.path(),
            &task_id,
            AgentSchedulerMoveTaskPayloadDto {
                from_status_key: Some("pending".to_string()),
                to_status_key: "running".to_string(),
                to_status: Some(AgentTaskStatusDto::Running),
                order_no: Some(9),
            },
            Some("move to execution"),
            TimestampMs(20),
        )?
        .expect("task should move");
    assert_eq!(moved.task.status, AgentTaskStatus::Running);
    assert_eq!(moved.task.metadata["task_board.status_key"], "running");
    assert_eq!(moved.task.metadata["order_no"], 9);
    assert_eq!(moved.event.payload["command"], "move");
    assert_eq!(moved.event.from_status_key.as_deref(), Some("pending"));
    assert_eq!(moved.event.to_status_key.as_deref(), Some("running"));

    let mismatch = match service.move_task(
        temp.path(),
        &task_id,
        AgentSchedulerMoveTaskPayloadDto {
            from_status_key: Some("pending".to_string()),
            to_status_key: "completed".to_string(),
            to_status: Some(AgentTaskStatusDto::Completed),
            order_no: None,
        },
        None,
        TimestampMs(21),
    ) {
        Ok(_) => panic!("stale source status should be rejected"),
        Err(error) => error,
    };
    assert!(mismatch.to_string().contains("not pending"));

    let archived = service
        .archive_task(temp.path(), &task_id, Some("done for now"), TimestampMs(30))?
        .expect("task should archive");
    assert_eq!(archived.task.status, AgentTaskStatus::Running);
    assert_eq!(archived.task.metadata["task_board.status_key"], "running");
    assert_eq!(archived.task.metadata["task_board.archived"], true);
    assert_eq!(
        archived.task.metadata.get("selected_worktree_path"),
        moved.task.metadata.get("selected_worktree_path"),
    );
    assert_eq!(archived.event.to_status_key.as_deref(), Some("running"));

    let resolved = service
        .update_metadata(
            temp.path(),
            &task_id,
            AgentSchedulerTaskMetadataPatchDto { resolved: Some(true), ..Default::default() },
            None,
            TimestampMs(35),
        )?
        .expect("resolution should update");
    assert_eq!(resolved.task.metadata[vw_api_agent_scheduler::TASK_RESOLVED_METADATA_KEY], true);
    let resolved_at_key = vw_api_agent_scheduler::TASK_RESOLVED_AT_METADATA_KEY;
    assert_eq!(resolved.task.metadata[resolved_at_key], 35);
    assert_eq!(resolved.task.metadata["task_board.archived"], true);
    assert_eq!(resolved.task.metadata["task_board.status_key"], "running");
    let retried = service
        .update_metadata(
            temp.path(),
            &task_id,
            AgentSchedulerTaskMetadataPatchDto { resolved: Some(true), ..Default::default() },
            None,
            TimestampMs(36),
        )?
        .expect("resolution can be retried");
    assert_eq!(retried.task.metadata[resolved_at_key], 35);

    let restored = service
        .restore_task_checked(temp.path(), &task_id, Some("restore"), TimestampMs(40), true, None)?
        .expect("archived task should restore");
    assert_eq!(restored.task.status, AgentTaskStatus::Running);
    assert_eq!(restored.task.metadata["task_board.status_key"], "running");
    assert!(restored.task.metadata.get("task_board.archived").is_none());
    assert_eq!(restored.task.metadata[resolved_at_key], 35);

    use vw_api_agent_scheduler::{AgentSchedulerTaskResolution, TASK_RESOLUTION_METADATA_KEY};

    let observed = service
        .update_metadata(
            temp.path(),
            &task_id,
            AgentSchedulerTaskMetadataPatchDto {
                resolution: Some(AgentSchedulerTaskResolution::UnderObservation),
                ..Default::default()
            },
            None,
            TimestampMs(44),
        )?
        .expect("observation should update");
    assert_eq!(observed.task.metadata[TASK_RESOLUTION_METADATA_KEY], "under_observation");
    assert!(observed.task.metadata.get(resolved_at_key).is_none());

    let reopened = service
        .update_metadata(
            temp.path(),
            &task_id,
            AgentSchedulerTaskMetadataPatchDto { resolved: Some(false), ..Default::default() },
            None,
            TimestampMs(45),
        )?
        .expect("resolution can be cleared");
    assert!(reopened.task.metadata.get(resolved_at_key).is_none());
    assert_eq!(reopened.task.metadata[TASK_RESOLUTION_METADATA_KEY], "unresolved");

    let deleted = service
        .soft_delete_task(temp.path(), &task_id, None, TimestampMs(50))?
        .expect("task should soft delete");
    assert_eq!(deleted.task.metadata["task_board.deleted"], true);
    assert!(
        service.restore_task_checked(temp.path(), &task_id, None, TimestampMs(55), true, None).is_err()
    );

    let restored = service
        .restore_task(temp.path(), &task_id, None, TimestampMs(60))?
        .expect("deleted task should restore");
    assert!(restored.task.metadata.get("task_board.deleted").is_none());

    let logs = store.list_task_logs(temp.path(), &task_id)?;
    assert!(logs.iter().any(|log| log.message == "move to execution"));
    assert!(
        logs.iter()
            .any(|log| log.message == "accepted agent scheduler task board command soft_delete")
    );
    assert!(
        service
            .archive_task(temp.path(), &TaskId::new("missing")?, None, TimestampMs(70))?
            .is_none()
    );
    Ok(())
}

#[test]
fn task_board_service_imports_legacy_tasks_and_tracks_skipped_records() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let store = AgentSchedulerStore::new();
    store.initialize_project(temp.path())?;
    let service = AgentTaskBoardService::new(&store);
    store.create_task(
        temp.path(),
        new_board_task("existing-task", "pending", AgentTaskStatus::Queued)?,
    )?;

    let mut existing = legacy_import(json!({}));
    existing.task_id = "existing-task".into();
    let mut created = legacy_import(json!({"source": "legacy"}));
    created.task_id = "created-task".into();
    created.title = "Created legacy".to_string();
    created.status_key = Some("code_complete".to_string());
    created.prompt = "ship it".to_string();

    let dry_run = service.import_legacy_tasks(
        temp.path(),
        None,
        vec![existing.clone(), created.clone()],
        true,
        TimestampMs(200),
    )?;
    assert_eq!(dry_run.imported, 0);
    assert_eq!(dry_run.skipped, 2);
    assert!(dry_run.events.is_empty());
    assert!(store.load_task(temp.path(), &TaskId::new("created-task")?)?.is_none());

    let imported = service.import_legacy_tasks(
        temp.path(),
        None,
        vec![existing, created],
        false,
        TimestampMs(210),
    )?;
    assert_eq!(imported.imported, 1);
    assert_eq!(imported.skipped, 1);
    assert_eq!(imported.events.len(), 1);
    let created = store
        .load_task(temp.path(), &TaskId::new("created-task")?)?
        .expect("legacy task should be imported");
    assert_eq!(created.title, "Created legacy");
    assert_eq!(created.status, AgentTaskStatus::Submitted);
    assert_eq!(created.metadata["source"], "legacy");
    assert_eq!(created.metadata["prompt"], "ship it");
    Ok(())
}

#[test]
fn released_and_unreleased_versions_can_be_linked_to_the_same_task() -> Result<()> {
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskLabelDto, AgentSchedulerTaskReleaseDto, AgentSchedulerTaskReleaseSelection,
        AgentSchedulerTaskReleaseStatus, TASK_AFFECTED_VERSION_IDS_METADATA_KEY, TASK_RELEASE_IDS_METADATA_KEY,
    };

    let project = tempfile::tempdir()?;
    let store = AgentSchedulerStore::new();
    store.initialize_project(project.path())?;
    store.edit_task_releases(project.path(), |releases| {
        releases.extend([
            ("next", AgentSchedulerTaskReleaseStatus::Unreleased),
            ("previous", AgentSchedulerTaskReleaseStatus::Released),
        ].map(|(id, status)| AgentSchedulerTaskReleaseDto {
            definition: AgentSchedulerTaskLabelDto {
                id: id.to_owned(),
                name: id.to_owned(),
                color: "#14B8A6".to_owned(),
                description: String::new(),
                archived: false,
            },
            status,
            owner: None,
            start_date: None,
            release_date: None,
        }));
        Ok(())
    })?;
    let mut task = new_board_task("task-releases", "pending", AgentTaskStatus::Queued)?;
    let task_id = task.id.clone();
    task.metadata[TASK_RELEASE_IDS_METADATA_KEY] = json!(["previous"]);
    task.metadata[TASK_AFFECTED_VERSION_IDS_METADATA_KEY] = json!(["previous", "next"]);
    store.create_task(project.path(), task)?;

    let service = AgentTaskBoardService::new(&store);
    let update = |patch| service.update_metadata(project.path(), &task_id, patch, None, TimestampMs(2));
    let set = |release_id: &str| {
        update(AgentSchedulerTaskMetadataPatchDto {
            release_selection: Some(AgentSchedulerTaskReleaseSelection::Set {
                release_id: release_id.to_owned(),
                selected: true,
            }),
            ..Default::default()
        })
    };
    set("next")?;
    set("next")?;
    assert!(set("other-project-release").is_err());

    let stored = store.load_task(project.path(), &task_id)?.expect("stored task");
    assert_eq!(stored.metadata[TASK_AFFECTED_VERSION_IDS_METADATA_KEY], json!(["next", "previous"]));
    update(AgentSchedulerTaskMetadataPatchDto {
        affected_version_selection: Some(AgentSchedulerTaskReleaseSelection::Clear),
        ..Default::default()
    })?;
    let stored = store.load_task(project.path(), &task_id)?.expect("stored task after clearing affected versions");
    assert_eq!(stored.metadata[TASK_AFFECTED_VERSION_IDS_METADATA_KEY], json!([]));
    assert_eq!(stored.metadata[TASK_RELEASE_IDS_METADATA_KEY], json!(["next", "previous"]));
    Ok(())
}

#[test]
fn acp_native_07_patch_preserves_resets_and_rebinds() -> Result<()> {
    let mut legacy = legacy_import(json!({}));
    legacy.model = "acp://native".into();
    legacy.acp_agent = Some("test".into());
    let selection = json!({"backend":"test","values":[{"address":"model","value":"vendor/id"}]});
    legacy.acp_native_selection = Some(Some(serde_json::from_value(selection.clone())?));
    let task = new_task_from_legacy_import(legacy, None)?;
    let mut metadata = task.metadata.as_object().unwrap().clone();
    apply_metadata_patch(&mut metadata, Default::default(), TimestampMs(3))?;
    assert_eq!(metadata["acp_native_selection"], selection);
    for (patch, present) in [
        (json!({"acp_native_selection":null}), false),
        (json!({"acp_native_selection":selection}), true),
        (json!({"acp_agent":"other"}), false),
    ] {
        apply_metadata_patch(&mut metadata, serde_json::from_value(patch)?, TimestampMs(4))?;
        assert_eq!(metadata.contains_key("acp_native_selection"), present);
    }
    assert!(
        apply_metadata_patch(
            &mut metadata,
            serde_json::from_value(json!({
                "metadata_merge":{"acp_native_selection":selection}
            }))?,
            TimestampMs(5)
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn acp_native_13_runtime_metadata_cannot_replace_route() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = AgentSchedulerStore::new();
    store.initialize_project(dir.path())?;
    let id = crate::domain::TaskId::new("protected-route")?;
    let mut task = crate::local_runner_tests::finite_task(&id)?;
    task.metadata = json!({"model":"acp://native","acp_agent":"custom",
        "acp_native_selection":{"backend":"custom","values":[{"address":"model","value":"a"}]}});
    let expected = task.metadata.clone();
    store.create_task(dir.path(), task)?;
    let updated = store
        .transition_task_status_with_metadata(
            dir.path(),
            &id,
            AgentTaskStatus::Assigned,
            json!({"model":"forged","acp_native_selection":false}),
            TimestampMs(3),
        )?
        .unwrap();
    assert_eq!(updated.metadata["model"], expected["model"]);
    assert_eq!(updated.metadata["acp_native_selection"], expected["acp_native_selection"]);
    Ok(())
}

#[test]
fn acp_native_13_legacy_route_validates_binding_and_rejects_forgery() -> Result<()> {
    use crate::runner::local::task_native_selection;
    let selection = json!({"backend":"custom","values":[{"address":"model","value":"model / 一"}]});
    assert!(
        new_task_from_legacy_import(legacy_import(json!({"acp_native_selection":selection})), None)
            .is_err()
    );
    let mut legacy = legacy_import(json!({}));
    legacy.model = "acp://native".into();
    legacy.acp_agent = Some("custom".into());
    legacy.acp_native_selection = Some(Some(serde_json::from_value(selection.clone())?));
    let imported = new_task_from_legacy_import(legacy, None)?;
    let mut task = stored_task(AgentTaskStatus::Queued, imported.metadata);
    assert!(!crate::task_board::has_workflow_entry(&task));
    assert_eq!(serde_json::to_value(task_native_selection(&task)?)?, selection);
    for backend in [json!(null), json!("default"), json!("changed")] {
        task.metadata["acp_agent"] = backend;
        assert!(task_native_selection(&task).is_err());
    }
    task.metadata["acp_agent"] = json!("custom");
    task.metadata["acp_native_selection"]["values"] = json!([]);
    assert!(task_native_selection(&task).is_err());
    Ok(())
}
