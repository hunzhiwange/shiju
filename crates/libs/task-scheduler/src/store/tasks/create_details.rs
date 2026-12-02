use std::collections::HashSet;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskBoardCreateDetailsDto, TASK_LABEL_IDS_METADATA_KEY,
};

use super::{
    NewAgentTask, StoredAgentTask, TASK_LABELS_META_KEY, TASK_PROPERTIES_META_KEY, TaskId,
    apply_task_property_changes, parse_directory, validate_task_label_ids,
};
use crate::state_machine::AgentTaskStatus;
use crate::task_board::detail::{
    COLLABORATION_KEY, PARENT_TASK_KEY, initial_collaboration, parent_task_id, validate_assignee,
};

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct TaskBoardCreateInputError(#[source] anyhow::Error);

fn invalid(error: anyhow::Error) -> TaskBoardCreateInputError {
    TaskBoardCreateInputError(error)
}

pub(in crate::store) fn prepare_creation(
    task: &mut NewAgentTask,
    details: Option<AgentSchedulerTaskBoardCreateDetailsDto>,
    mut load_directory: impl FnMut(&str) -> Result<Option<String>>,
) -> Result<(Option<TaskId>, Vec<TaskId>)> {
    if let Some(value) = task.metadata.get(TASK_LABEL_IDS_METADATA_KEY) {
        let ids = serde_json::from_value(value.clone())
            .context("invalid task label IDs")
            .map_err(invalid)?;
        let labels = parse_directory(load_directory(TASK_LABELS_META_KEY)?)?;
        let ids = validate_task_label_ids(ids, &labels, &Value::Null).map_err(invalid)?;
        task.metadata[TASK_LABEL_IDS_METADATA_KEY] = json!(ids);
    }
    let Some(details) = details else {
        return Ok((None, Vec::new()));
    };
    if !details.properties.is_empty() {
        let properties = parse_directory(load_directory(TASK_PROPERTIES_META_KEY)?)?;
        apply_task_property_changes(&mut task.metadata, &properties, details.properties)
            .map_err(invalid)?;
    }
    if let Some(assignee) = task.metadata.get("assignee").and_then(Value::as_str) {
        let assignee = validate_assignee(assignee).map_err(invalid)?.to_owned();
        task.metadata["assignee"] = json!(assignee);
    }
    if details.start_date.is_some() || details.due_date.is_some() {
        let collaboration =
            initial_collaboration(details.start_date, details.due_date).map_err(invalid)?;
        let metadata = task
            .metadata
            .as_object_mut()
            .context("task metadata must be an object")
            .map_err(invalid)?;
        metadata.insert(COLLABORATION_KEY.to_owned(), serde_json::to_value(collaboration)?);
    }
    let parent = details.parent_task_id.map(TaskId::new).transpose().map_err(invalid)?;
    let mut seen = HashSet::new();
    let children = details
        .child_task_ids
        .into_iter()
        .map(TaskId::new)
        .collect::<Result<Vec<_>>>()
        .map_err(invalid)?
        .into_iter()
        .filter(|id| seen.insert(id.clone()))
        .collect();
    Ok((parent, children))
}

pub(in crate::store) fn prepare_relations(
    task: &mut NewAgentTask,
    parent: Option<TaskId>,
    children: Vec<TaskId>,
    mut load_task: impl FnMut(&TaskId) -> Result<Option<StoredAgentTask>>,
) -> Result<Vec<StoredAgentTask>> {
    if parent.as_ref() == Some(&task.id) || children.contains(&task.id) {
        bail!(invalid(anyhow!("task cannot be its own parent or child")));
    }
    if let Some(parent) = &parent {
        let mut ancestor = related_task(parent, &mut load_task)?;
        let mut visited = HashSet::new();
        loop {
            if !visited.insert(ancestor.id.clone()) || children.contains(&ancestor.id) {
                bail!(invalid(anyhow!("task relationships cannot create a cycle")));
            }
            let Some(id) = parent_task_id(&ancestor.metadata) else {
                break;
            };
            let id = TaskId::new(id)?;
            if id == task.id {
                bail!(invalid(anyhow!("task relationships cannot create a cycle")));
            }
            let Some(next) = load_task(&id)? else {
                break;
            };
            ancestor = next;
        }
    }
    let mut updated_children = Vec::with_capacity(children.len());
    for child in children {
        let mut child = related_task(&child, &mut load_task)?;
        let metadata = child.metadata.as_object_mut().context("task metadata must be an object")?;
        metadata.insert(PARENT_TASK_KEY.to_owned(), json!(task.id.as_str()));
        child.updated_at_ms.0 = child.updated_at_ms.0.max(task.created_at_ms.0);
        updated_children.push(child);
    }
    if let Some(parent) = parent {
        let metadata = task
            .metadata
            .as_object_mut()
            .context("task metadata must be an object")
            .map_err(invalid)?;
        metadata.insert(PARENT_TASK_KEY.to_owned(), json!(parent.as_str()));
    }
    Ok(updated_children)
}

fn related_task(
    id: &TaskId,
    load_task: &mut impl FnMut(&TaskId) -> Result<Option<StoredAgentTask>>,
) -> Result<StoredAgentTask> {
    load_task(id)?
        .filter(|task| {
            !matches!(task.status, AgentTaskStatus::Archived | AgentTaskStatus::Cancelled)
                && !super::bool_metadata_field(&task.metadata, "task_board.archived")
                && !super::bool_metadata_field(&task.metadata, "task_board.deleted")
        })
        .with_context(|| format!("related task is unavailable in this project: {}", id.as_str()))
        .map_err(invalid)
        .map_err(Into::into)
}
