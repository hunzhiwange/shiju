use anyhow::{Context, Result, anyhow, ensure};
use rusqlite::TransactionBehavior;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;
use vw_api_agent_scheduler::{AgentSchedulerScope, AgentSchedulerTaskBoardCreateDetailsDto};

use super::create_details::invalid;
use super::{
    NewAgentTask, StoredAgentTask, assign_task_number, insert_new_task, load_meta,
    load_task_in_scope, next_task_number, task_kind_key, upsert_meta, validate_new_task,
};
use crate::{
    domain::TaskId,
    events::AgentEventKind,
    state_machine::AgentTaskKind,
    store::{
        AgentSchedulerStorageContext, AgentSchedulerStore,
        events::{AppendAgentEventRequest, insert_event_with_conn},
        open_initialized_connection, open_locked_initialized_connection, postgres_provider,
    },
};

pub struct TaskTreeCreateNode {
    pub task: NewAgentTask,
    /// Index of an earlier node. The root may use an existing parent in its details.
    pub parent_index: Option<usize>,
    pub details: AgentSchedulerTaskBoardCreateDetailsDto,
}

#[derive(Debug, thiserror::Error)]
#[error("this task tree request ID was already used with different content")]
pub struct TaskTreeCreateConflict;

pub(in crate::store) struct TaskTreeReceiptKey {
    pub key: String,
    fingerprint: String,
}

#[derive(Serialize, Deserialize)]
struct TaskTreeReceipt {
    fingerprint: String,
    task_ids: Vec<String>,
}

impl TaskTreeReceiptKey {
    fn new(scope: &AgentSchedulerScope, request_id: Uuid, request_content: &[u8]) -> Self {
        let mut digest = Sha256::new();
        digest.update(scope.project_scope().user_id().as_ref().as_bytes());
        digest.update([0]);
        digest.update(request_content);
        Self {
            key: format!("task_tree_creation:{request_id}"),
            fingerprint: format!("{:x}", digest.finalize()),
        }
    }

    pub(in crate::store) fn replay(
        &self,
        receipt: Option<String>,
        mut load_task: impl FnMut(&TaskId) -> Result<Option<StoredAgentTask>>,
    ) -> Result<Option<Vec<StoredAgentTask>>> {
        let Some(receipt) = receipt else { return Ok(None) };
        let receipt: TaskTreeReceipt = serde_json::from_str(&receipt)?;
        if receipt.fingerprint != self.fingerprint {
            return Err(TaskTreeCreateConflict.into());
        }
        ensure!(!receipt.task_ids.is_empty(), "empty task tree receipt");
        let tasks = receipt
            .task_ids
            .into_iter()
            .map(|id| {
                load_task(&TaskId::new(id)?)?
                    .context("task from this creation request no longer exists")
            })
            .collect::<Result<_>>()?;
        Ok(Some(tasks))
    }

    pub(in crate::store) fn encode(&self, tasks: &[StoredAgentTask]) -> Result<String> {
        Ok(serde_json::to_string(&TaskTreeReceipt {
            fingerprint: self.fingerprint.clone(),
            task_ids: tasks.iter().map(|task| task.id.as_str().to_owned()).collect(),
        })?)
    }
}

impl AgentSchedulerStore {
    /// Check the receipt before validating the current workflow, which can change after creation.
    pub fn replay_task_tree(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        request_id: Uuid,
        request_content: &[u8],
    ) -> Result<Option<Vec<StoredAgentTask>>> {
        let scope = context.storage_scope()?;
        let receipt = TaskTreeReceiptKey::new(&scope, request_id, request_content);
        if let Some(store) = postgres_provider(self, context)? {
            return store.replay_task_tree(&scope, &receipt);
        }
        let conn = open_initialized_connection(self, context)?;
        receipt.replay(load_meta(&conn, &scope, &receipt.key)?, |id| {
            load_task_in_scope(&conn, &scope, id)
        })
    }

    /// Persist tasks, relation logs, creation events and the receipt as a single unit.
    pub fn create_task_tree(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        request_id: Uuid,
        request_content: &[u8],
        nodes: Vec<TaskTreeCreateNode>,
    ) -> Result<(Vec<StoredAgentTask>, bool)> {
        let scope = context.storage_scope()?;
        let receipt = TaskTreeReceiptKey::new(&scope, request_id, request_content);
        if let Some(store) = postgres_provider(self, context)? {
            return store.create_task_tree(&scope, &receipt, nodes);
        }
        let (_guard, mut conn) = open_locked_initialized_connection(self, context)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(tasks) = receipt.replay(load_meta(&tx, &scope, &receipt.key)?, |id| {
            load_task_in_scope(&tx, &scope, id)
        })? {
            return Ok((tasks, false));
        }
        let tasks = persist_tree(nodes, |mut task, details| {
            assign_task_number(&mut task, next_task_number(&tx, scope.project_scope())?);
            let stored = insert_new_task(&tx, &scope, task, Some(details))?;
            insert_event_with_conn(&tx, &scope, task_created_event(&stored))?;
            Ok(stored)
        })?;
        upsert_meta(&tx, &scope, &receipt.key, &receipt.encode(&tasks)?)?;
        tx.commit()?;
        Ok((tasks, true))
    }
}

pub(in crate::store) fn persist_tree(
    nodes: Vec<TaskTreeCreateNode>,
    mut insert: impl FnMut(
        NewAgentTask,
        AgentSchedulerTaskBoardCreateDetailsDto,
    ) -> Result<StoredAgentTask>,
) -> Result<Vec<StoredAgentTask>> {
    if nodes.is_empty() {
        return Err(invalid(anyhow!("task tree is empty")).into());
    }
    let mut stored: Vec<StoredAgentTask> = Vec::with_capacity(nodes.len());
    for (index, TaskTreeCreateNode { task, parent_index, mut details }) in
        nodes.into_iter().enumerate()
    {
        validate_new_task(&task).map_err(invalid)?;
        if task.kind != AgentTaskKind::Finite {
            return Err(invalid(anyhow!("task trees only support finite tasks")).into());
        }
        match parent_index {
            None if index == 0 => {}
            Some(parent) if details.parent_task_id.is_none() && parent < index => {
                details.parent_task_id = Some(stored[parent].id.as_str().to_owned());
            }
            _ => return Err(invalid(anyhow!("invalid task tree parent")).into()),
        }
        stored.push(insert(task, details)?);
    }
    Ok(stored)
}

pub fn task_created_event(task: &StoredAgentTask) -> AppendAgentEventRequest {
    AppendAgentEventRequest {
        task_id: Some(task.id.clone()),
        run_id: None,
        worker_id: task.assigned_to.clone(),
        team_id: task.team_id.clone(),
        kind: AgentEventKind::TaskCreated,
        from_status: None,
        to_status: Some(task.status),
        from_status_key: None,
        to_status_key: None,
        message: format!("created agent scheduler task {}", task.id.as_str()),
        payload: json!({
            "task_id": task.id.as_str(),
            "title": task.title,
            "kind": task_kind_key(task.kind),
            "status": task.status.as_str(),
        }),
        created_at_ms: task.created_at_ms,
    }
}
