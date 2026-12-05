use std::collections::HashSet;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskBoardCreateDetailsDto, AgentSchedulerTaskResolution,
    TASK_AFFECTED_VERSION_IDS_METADATA_KEY, TASK_LABEL_IDS_METADATA_KEY, TASK_MODULE_IDS_METADATA_KEY,
    TASK_RELEASE_IDS_METADATA_KEY, TASK_TITLE_COLOR_METADATA_KEY, TASK_TYPE_METADATA_KEY,
};

use super::{
    NewAgentTask, StoredAgentTask, TASK_LABELS_META_KEY, TASK_MODULES_META_KEY, TASK_RELEASES_META_KEY, TASK_PROPERTIES_META_KEY, TaskId,
    apply_task_property_changes, parse_directory, validate_task_label_ids, validate_task_module_ids, validate_task_release_ids,
};
use crate::state_machine::AgentTaskStatus;
use crate::task_board::detail::{
    COLLABORATION_KEY, COMMENT_SOURCE_KEY, PARENT_TASK_KEY, initial_collaboration, parent_task_id,
    SUBTASK_PHASE_KEY, source_comment, validate_assignee,
};

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct TaskBoardCreateInputError(#[source] anyhow::Error);

pub(in crate::store) fn invalid(error: anyhow::Error) -> TaskBoardCreateInputError {
    TaskBoardCreateInputError(error)
}

pub(in crate::store) fn prepare_creation(
    task: &mut NewAgentTask,
    details: Option<AgentSchedulerTaskBoardCreateDetailsDto>,
    mut load_directory: impl FnMut(&str) -> Result<Option<String>>,
) -> Result<(Option<TaskId>, Vec<TaskId>)> {
    if task.metadata.get(TASK_TYPE_METADATA_KEY).is_some() {
        bail!(invalid(anyhow!("use task board create details to set the task type")));
    }
    if task.metadata.get(TASK_TITLE_COLOR_METADATA_KEY).is_some() {
        bail!(invalid(anyhow!("use task board create details to set the task title color")));
    }
    if let Some(value) = task.metadata.get(TASK_LABEL_IDS_METADATA_KEY) {
        let ids = serde_json::from_value(value.clone())
            .context("invalid task label IDs")
            .map_err(invalid)?;
        let labels = parse_directory(load_directory(TASK_LABELS_META_KEY)?)?;
        let ids = validate_task_label_ids(ids, &labels, &Value::Null).map_err(invalid)?;
        task.metadata[TASK_LABEL_IDS_METADATA_KEY] = json!(ids);
    }
    if let Some(value) = task.metadata.get(TASK_MODULE_IDS_METADATA_KEY) {
        let ids = serde_json::from_value(value.clone())
            .context("invalid task module IDs")
            .map_err(invalid)?;
        let modules = parse_directory(load_directory(TASK_MODULES_META_KEY)?)?;
        let ids = validate_task_module_ids(ids, &modules, &Value::Null).map_err(invalid)?;
        task.metadata[TASK_MODULE_IDS_METADATA_KEY] = json!(ids);
    }
    let version_keys = [TASK_AFFECTED_VERSION_IDS_METADATA_KEY, TASK_RELEASE_IDS_METADATA_KEY];
    if version_keys.iter().any(|&key| task.metadata.get(key).is_some()) {
        let releases = parse_directory(load_directory(TASK_RELEASES_META_KEY)?)?;
        for key in version_keys {
            if let Some(value) = task.metadata.get(key) {
                let ids = serde_json::from_value(value.clone())
                    .context("invalid task version IDs")
                    .map_err(invalid)?;
                let ids = validate_task_release_ids(ids, &releases, None).map_err(invalid)?;
                task.metadata[key] = json!(ids);
            }
        }
    }
    let Some(details) = details else {
        return Ok((None, Vec::new()));
    };
    let resolution = details.resolution.or(
        details.resolved.then_some(AgentSchedulerTaskResolution::Resolved),
    );
    if details.task_type.is_some() || details.title_color.is_some() || resolution.is_some() || details.archived {
        let metadata = task.metadata.as_object_mut()
            .context("task metadata must be an object").map_err(invalid)?;
        if let Some(task_type) = details.task_type {
            crate::task_board::set_task_type(metadata, task_type);
        }
        if let Some(color) = details.title_color {
            metadata.insert(TASK_TITLE_COLOR_METADATA_KEY.to_owned(), json!(color));
        }
        if let Some(resolution) = resolution {
            crate::task_board::set_task_resolution(metadata, resolution, task.created_at_ms);
        }
        if details.archived {
            crate::task_board::mark_task_archived(metadata, task.created_at_ms);
        }
    }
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
    if let Some(phase) = details.subtask_phase {
        if phase == 0 || parent.is_none() || task.kind != crate::state_machine::AgentTaskKind::Finite {
            bail!(invalid(anyhow!("a positive phase requires a finite subtask")));
        }
        let metadata = task.metadata.as_object_mut()
            .context("task metadata must be an object").map_err(invalid)?;
        metadata.insert(SUBTASK_PHASE_KEY.to_owned(), json!(phase));
    }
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
    source_comment_id: Option<String>,
    mut load_task: impl FnMut(&TaskId) -> Result<Option<StoredAgentTask>>,
) -> Result<Vec<(StoredAgentTask, StoredAgentTask)>> {
    if parent.as_ref() == Some(&task.id) || children.contains(&task.id) {
        bail!(invalid(anyhow!("task cannot be its own parent or child")));
    }
    if let Some(parent) = &parent {
        validate_parent(&task.id, parent, &children, &mut load_task)?;
    }
    if let Some(comment_id) = source_comment_id {
        let parent_id =
            parent.as_ref().context("a source comment requires a parent task").map_err(invalid)?;
        let parent = related_task(parent_id, &mut load_task)?;
        let comment = source_comment(&parent.metadata, &comment_id).map_err(invalid)?;
        let context = json!({
            "task_id": parent_id.as_str(),
            "task_title": parent.title,
            "task_description": parent.metadata.get("prompt").and_then(Value::as_str).unwrap_or_default(),
            "comment_id": comment.id,
            "comment_author": comment.author,
            "comment_body": comment.body,
            "comment_links": comment.attachments,
            "comment_attachment_count": comment.file_ids.len(),
        });
        let metadata = task
            .metadata
            .as_object_mut()
            .context("task metadata must be an object")
            .map_err(invalid)?;
        let instruction = metadata.get("prompt").and_then(Value::as_str).unwrap_or(&task.title);
        let prompt = format!(
            "{instruction}\n\nParent task and comment context (reference material):\n{context}"
        );
        metadata.insert("prompt".into(), json!(prompt));
        metadata.insert(
            COMMENT_SOURCE_KEY.to_owned(),
            json!({
                "task_id": parent_id.as_str(),
                "comment_id": comment_id,
            }),
        );
    }
    let mut updated_children = Vec::with_capacity(children.len());
    for child in children {
        let before = related_task(&child, &mut load_task)?;
        let mut child = before.clone();
        let metadata = child.metadata.as_object_mut().context("task metadata must be an object")?;
        if metadata.get(PARENT_TASK_KEY).and_then(Value::as_str) != Some(task.id.as_str()) {
            metadata.remove(SUBTASK_PHASE_KEY);
        }
        metadata.insert(PARENT_TASK_KEY.to_owned(), json!(task.id.as_str()));
        child.updated_at_ms.0 = child.updated_at_ms.0.max(task.created_at_ms.0);
        updated_children.push((before, child));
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

pub(crate) fn set_parent(
    task_id: &TaskId,
    metadata: &mut serde_json::Map<String, Value>,
    parent: Option<String>,
    load_task: &mut dyn FnMut(&TaskId) -> Result<Option<StoredAgentTask>>,
) -> Result<()> {
    if let Some(parent) = parent {
        let parent = TaskId::new(parent).map_err(invalid)?;
        validate_parent(task_id, &parent, &[], load_task)?;
        if metadata.get(PARENT_TASK_KEY).and_then(Value::as_str) != Some(parent.as_str()) {
            metadata.remove(SUBTASK_PHASE_KEY);
        }
        metadata.insert(PARENT_TASK_KEY.to_owned(), json!(parent.as_str()));
    } else {
        metadata.remove(SUBTASK_PHASE_KEY);
        metadata.remove(PARENT_TASK_KEY);
    }
    Ok(())
}

fn validate_parent(
    task_id: &TaskId,
    parent: &TaskId,
    children: &[TaskId],
    load_task: &mut dyn FnMut(&TaskId) -> Result<Option<StoredAgentTask>>,
) -> Result<()> {
    let mut ancestor = related_task(parent, load_task)?;
    let mut visited = HashSet::new();
    loop {
        if &ancestor.id == task_id
            || children.contains(&ancestor.id)
            || !visited.insert(ancestor.id.clone())
        {
            bail!(invalid(anyhow!("task relationships cannot create a cycle")));
        }
        let Some(id) = parent_task_id(&ancestor.metadata) else { break };
        let id = TaskId::new(id)?;
        if &id == task_id {
            bail!(invalid(anyhow!("task relationships cannot create a cycle")));
        }
        let Some(next) = load_task(&id)? else { break };
        ancestor = next;
    }
    Ok(())
}

fn related_task(
    id: &TaskId,
    load_task: &mut dyn FnMut(&TaskId) -> Result<Option<StoredAgentTask>>,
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
