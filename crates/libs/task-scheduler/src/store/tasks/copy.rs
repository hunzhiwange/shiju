use std::collections::{HashMap, HashSet};

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, TransactionBehavior, params};
use serde_json::{Map, Value, json};
use vw_api_agent_scheduler::{
    AgentSchedulerScope, TASK_AFFECTED_VERSION_IDS_METADATA_KEY, TASK_LABEL_IDS_METADATA_KEY,
    TASK_MODULE_IDS_METADATA_KEY, TASK_PROPERTY_VALUES_METADATA_KEY, TASK_RELEASE_IDS_METADATA_KEY,
    TASK_TITLE_COLOR_METADATA_KEY, TASK_TYPE_METADATA_KEY,
};
use vw_api_chat_identity::ReasoningEffortDto;
use vw_api_task::TaskPoolWorkflowSnapshotDto;
use vw_api_transport::TimestampMs;

use crate::events::AgentEventKind;
use crate::state_machine::{AgentTaskKind, AgentTaskStatus};
use crate::store::events::{AppendAgentEventRequest, insert_event_with_conn};
use crate::store::logs::{copied_task_log, insert_task_log_with_conn};
use crate::task_board::apply_workflow_status;
use crate::task_board::detail::{
    COLLABORATION_KEY, CREATOR_KEY, PARENT_TASK_KEY, SUBTASK_PHASE_KEY, copy_collaboration,
    link_task_copy, parent_task_id, subtask_phase,
};

use super::create_details::invalid;
use super::{
    AgentSchedulerStorageContext, AgentSchedulerStore, NewAgentTask, StoredAgentTask, TASK_COLUMNS,
    TaskId, bool_metadata_field, insert_task_with_conn, load_meta, load_task_in_scope,
    next_task_number, open_locked_initialized_connection, postgres_provider, scope_params,
    upsert_meta, write_related_task_metadata,
};

// Attachment ids are local to each task and are referenced directly by its description.
pub(in crate::store) const COPY_ATTACHMENTS: &str = "
    INSERT INTO scheduler_task_attachments (
        platform_id, company_id, project_id, task_id, id, name, size_bytes, content, created_at_ms
    )
    SELECT platform_id, company_id, project_id, $1, id, name, size_bytes, content, $2
    FROM scheduler_task_attachments
    WHERE platform_id = $3 AND company_id = $4 AND project_id = $5 AND task_id = $6";

impl AgentSchedulerStore {
    pub fn copy_task_tree(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        request_id: uuid::Uuid,
        workflow: &TaskPoolWorkflowSnapshotDto,
        now: TimestampMs,
    ) -> Result<Option<(Vec<StoredAgentTask>, bool)>> {
        let scope = context.storage_scope()?;
        let key = copy_request_key(&scope, task_id, request_id);
        if let Some(store) = postgres_provider(self, context)? {
            return store.copy_task_tree(&scope, task_id, &key, workflow, now);
        }
        let (_guard, mut conn) = open_locked_initialized_connection(self, context)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(ids) = load_meta(&tx, &scope, &key)? {
            return Ok(Some((
                load_copied_tasks(&ids, |id| load_task_in_scope(&tx, &scope, id))?,
                false,
            )));
        }
        let Some(mut original) = load_task_in_scope(&tx, &scope, task_id)? else {
            return Ok(None);
        };
        let sources = collect_copy_sources(&original, |parent| load_children(&tx, &scope, parent))?;
        let copies = prepare_copies(sources, &scope, workflow, now, || {
            next_task_number(&tx, scope.project_scope())
        })?;
        let (platform, company, project) = scope_params(&scope);
        let mut stored = Vec::with_capacity(copies.len());
        for (source, copy) in copies {
            insert_task_with_conn(&tx, &scope, &copy)?;
            tx.execute(
                COPY_ATTACHMENTS,
                params![copy.id.as_str(), now.0, platform, company, project, source.as_str()],
            )?;
            insert_event_with_conn(&tx, &scope, copy_event(&copy))?;
            stored.push(
                load_task_in_scope(&tx, &scope, &copy.id)?.context("copied task disappeared")?,
            );
        }
        link_task_copy(&mut original, &stored[0]).map_err(invalid)?;
        write_related_task_metadata(&tx, &scope, &original)?;
        let (log, activity) = copied_task_log(&scope, &original, &stored[0]);
        insert_task_log_with_conn(&tx, &scope, &log, None, Some(&activity))?;
        upsert_meta(&tx, &scope, &key, &copied_task_ids(&stored)?)?;
        tx.commit()?;
        Ok(Some((stored, true)))
    }
}

fn load_children(
    conn: &Connection,
    scope: &AgentSchedulerScope,
    parent: &TaskId,
) -> Result<Vec<StoredAgentTask>> {
    let (platform, company, project) = scope_params(scope);
    let mut statement = conn.prepare_cached(&format!(
        "SELECT {TASK_COLUMNS} FROM scheduler_tasks
         WHERE platform_id = ?1 AND company_id = ?2 AND project_id = ?3
           AND json_extract(metadata_json, '$.\"task_board.parent_task_id\"') = ?4
           AND COALESCE(json_type(metadata_json, '$.\"task_board.deleted\"'), '') != 'true'
         ORDER BY id"
    ))?;
    let rows = statement
        .query_map(params![platform, company, project, parent.as_str()], super::map_task_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn copy_request_key(
    scope: &AgentSchedulerScope,
    task_id: &TaskId,
    request_id: uuid::Uuid,
) -> String {
    let user = scope.project_scope().user_id().as_ref();
    format!("task_copy:{}:{user}:{}:{request_id}", user.len(), task_id.as_str())
}

pub(in crate::store) fn copied_task_ids(tasks: &[StoredAgentTask]) -> Result<String> {
    Ok(serde_json::to_string(&tasks.iter().map(|task| task.id.as_str()).collect::<Vec<_>>())?)
}

pub(in crate::store) fn load_copied_tasks(
    ids: &str,
    mut load_task: impl FnMut(&TaskId) -> Result<Option<StoredAgentTask>>,
) -> Result<Vec<StoredAgentTask>> {
    let ids = serde_json::from_str::<Vec<String>>(ids)?;
    ensure!(!ids.is_empty(), "task copy request contains no tasks");
    ids.into_iter()
        .map(|id| {
            load_task(&TaskId::new(id)?)?.context("task from this copy request no longer exists")
        })
        .collect()
}

pub(in crate::store) fn collect_copy_sources(
    root: &StoredAgentTask,
    mut load_children: impl FnMut(&TaskId) -> Result<Vec<StoredAgentTask>>,
) -> Result<Vec<StoredAgentTask>> {
    ensure!(
        root.status != AgentTaskStatus::Archived
            && !bool_metadata_field(&root.metadata, "task_board.archived")
            && !bool_metadata_field(&root.metadata, "task_board.deleted"),
        invalid(anyhow::anyhow!("task is no longer editable"))
    );
    let mut sources = vec![root.clone()];
    let mut visited = HashSet::from([root.id.clone()]);
    let mut index = 0;
    while index < sources.len() {
        for child in load_children(&sources[index].id)? {
            ensure!(
                visited.insert(child.id.clone()),
                invalid(anyhow::anyhow!("task hierarchy contains a cycle"))
            );
            sources.push(child);
        }
        index += 1;
    }
    Ok(sources)
}

pub(in crate::store) fn prepare_copies(
    sources: Vec<StoredAgentTask>,
    scope: &AgentSchedulerScope,
    workflow: &TaskPoolWorkflowSnapshotDto,
    now: TimestampMs,
    mut next_number: impl FnMut() -> Result<TaskId>,
) -> Result<Vec<(TaskId, NewAgentTask)>> {
    let mut copy_ids = HashMap::with_capacity(sources.len());
    let creator = scope.project_scope().user_id().as_ref();
    let mut copies = Vec::with_capacity(sources.len());
    for source in sources {
        let id = next_number()?;
        let root = copies.is_empty();
        let mut metadata = Map::new();
        for key in [
            "prompt",
            "priority",
            "assignee",
            "model",
            "agent",
            "acp_agent",
            TASK_TITLE_COLOR_METADATA_KEY,
            TASK_TYPE_METADATA_KEY,
            TASK_LABEL_IDS_METADATA_KEY,
            TASK_MODULE_IDS_METADATA_KEY,
            TASK_AFFECTED_VERSION_IDS_METADATA_KEY,
            TASK_RELEASE_IDS_METADATA_KEY,
            TASK_PROPERTY_VALUES_METADATA_KEY,
        ] {
            if let Some(value) = source.metadata.get(key) {
                metadata.insert(key.to_owned(), value.clone());
            }
        }
        if let Some(value) = source.metadata.get("reasoning_effort")
            && serde_json::from_value::<ReasoningEffortDto>(value.clone()).is_ok()
        {
            metadata.insert("reasoning_effort".to_owned(), value.clone());
        }
        metadata.insert(CREATOR_KEY.to_owned(), json!(creator));
        let collaboration = copy_collaboration(&source.metadata, root.then_some(&source.id))?;
        metadata.insert(COLLABORATION_KEY.to_owned(), serde_json::to_value(collaboration)?);
        if !root {
            let parent = parent_task_id(&source.metadata)
                .and_then(|parent| copy_ids.get(parent))
                .context("original parent was not copied")?;
            metadata.insert(PARENT_TASK_KEY.to_owned(), json!(parent));
            if let Some(phase) = subtask_phase(&source.metadata) {
                metadata.insert(SUBTASK_PHASE_KEY.to_owned(), json!(phase));
            }
        }
        let status = apply_workflow_status(workflow, &workflow.initial_status_key, &mut metadata)?;
        let task = NewAgentTask {
            spec_uri: format!("task-board/{}/spec.md", id.as_str()),
            meta_uri: format!("task-board/{}/meta.json", id.as_str()),
            title: source.title,
            id,
            kind: AgentTaskKind::Finite,
            status,
            assigned_to: source.assigned_to,
            team_id: source.team_id,
            room_id: None,
            project_room_id: None,
            delegated_to_team: None,
            schedule: None,
            timezone: None,
            next_scheduled_at: None,
            last_executed_at: None,
            dag: Vec::new(),
            metadata: Value::Object(metadata),
            created_at_ms: now,
        };
        copy_ids.insert(source.id.as_str().to_owned(), task.id.as_str().to_owned());
        copies.push((source.id, task));
    }
    Ok(copies)
}

pub(in crate::store) fn copy_event(task: &NewAgentTask) -> AppendAgentEventRequest {
    AppendAgentEventRequest {
        task_id: Some(task.id.clone()),
        run_id: None,
        worker_id: task.assigned_to.clone(),
        team_id: task.team_id.clone(),
        kind: AgentEventKind::TaskCreated,
        from_status: None,
        to_status: Some(task.status),
        from_status_key: None,
        to_status_key: task
            .metadata
            .get("task_board.status_key")
            .and_then(Value::as_str)
            .map(str::to_owned),
        message: format!("created agent scheduler task {}", task.id.as_str()),
        payload: json!({ "task_id": task.id.as_str(), "title": task.title, "status": task.status.as_str() }),
        created_at_ms: task.created_at_ms,
    }
}
