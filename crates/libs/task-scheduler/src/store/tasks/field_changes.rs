use anyhow::Result;
use serde::Deserialize;
use serde_json::Value;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskChangeField as Field, AgentSchedulerTaskChangeValue as Detail,
    AgentSchedulerTaskFieldChangeDto as Change, AgentSchedulerTaskLabelDto,
    AgentSchedulerTaskModuleDto, AgentSchedulerTaskPropertyDto, AgentSchedulerTaskPropertyValue,
    AgentSchedulerTaskReleaseDto, AgentSchedulerTaskResolution, AgentSchedulerTaskTimeTracking,
    AgentSchedulerTaskType, TASK_AFFECTED_VERSION_IDS_METADATA_KEY, TASK_LABEL_IDS_METADATA_KEY,
    TASK_MODULE_IDS_METADATA_KEY, TASK_PROPERTY_VALUES_METADATA_KEY, TASK_RELEASE_IDS_METADATA_KEY,
    TASK_RESOLUTION_METADATA_KEY, TASK_RESOLVED_METADATA_KEY, TASK_TITLE_COLOR_METADATA_KEY,
};

use super::{
    StoredAgentTask, TASK_LABELS_META_KEY, TASK_MODULES_META_KEY, TASK_PROPERTIES_META_KEY,
    TASK_RELEASES_META_KEY, parse_directory,
};
use crate::task_board::detail::{
    COLLABORATION_KEY, DUPLICATE_OF_TASK_KEY, PARENT_TASK_KEY, SUBTASK_PHASE_KEY,
};
use crate::task_board::task_is_archived;

pub(in crate::store) fn task_field_changes(
    before: &StoredAgentTask,
    after: &StoredAgentTask,
    mut load_directory: impl FnMut(&str) -> Result<Option<String>>,
) -> Result<Vec<Change>> {
    let (old, new) = (&before.metadata, &after.metadata);
    let mut changes = Vec::new();
    let (was_archived, archived) = (task_is_archived(before), task_is_archived(after));
    if old == new && before.assigned_to == after.assigned_to && was_archived == archived {
        return Ok(changes);
    }

    let mut add = |field, from, to| {
        if from != to {
            changes.push(Change { field, from, to });
        }
    };
    for (field, key) in
        [(Field::ParentTask, PARENT_TASK_KEY), (Field::DuplicateOf, DUPLICATE_OF_TASK_KEY)]
    {
        add(field, text(&old[key]), text(&new[key]));
    }
    add(Field::Archived, Some(Detail::Flag(was_archived)), Some(Detail::Flag(archived)));
    let deleted = |metadata: &Value| {
        Some(Detail::Flag(metadata["task_board.deleted"].as_bool().unwrap_or(false)))
    };
    add(Field::Deleted, deleted(old), deleted(new));
    let assignee = |task: &StoredAgentTask| {
        if let Some(assignee) = task.metadata["assignee"].as_str() {
            return (!assignee.is_empty()).then(|| Detail::Text(assignee.to_owned()));
        }
        task.assigned_to.as_ref().map(|id| Detail::Text(id.as_str().to_owned()))
    };
    add(Field::Assignee, assignee(before), assignee(after));
    let priority = |metadata: &Value| {
        Some(Detail::Text(metadata["priority"].as_u64().unwrap_or_default().to_string()))
    };
    add(Field::Priority, priority(old), priority(new));
    add(Field::SubtaskPhase, number(&old[SUBTASK_PHASE_KEY]), number(&new[SUBTASK_PHASE_KEY]));
    let task_type =
        |metadata| Some(Detail::TaskType(AgentSchedulerTaskType::from_metadata(metadata)));
    add(Field::TaskType, task_type(old), task_type(new));
    add(
        Field::TitleColor,
        color(&old[TASK_TITLE_COLOR_METADATA_KEY]),
        color(&new[TASK_TITLE_COLOR_METADATA_KEY]),
    );
    add(Field::Resolution, resolution(old), resolution(new));
    let (old_collaboration, new_collaboration) = (&old[COLLABORATION_KEY], &new[COLLABORATION_KEY]);
    if old_collaboration != new_collaboration {
        for (field, key) in [(Field::StartDate, "start_date"), (Field::DueDate, "due_date")] {
            add(field, text(&old_collaboration[key]), text(&new_collaboration[key]));
        }
        let followers = |collaboration: &Value| {
            list(ids(&collaboration["follower_ids"]).into_iter().map(str::to_owned).collect())
        };
        add(Field::Followers, followers(old_collaboration), followers(new_collaboration));
        let (old_tracking, new_tracking) =
            (&old_collaboration["time_tracking"], &new_collaboration["time_tracking"]);
        if old_tracking != new_tracking {
            let old_tracking =
                AgentSchedulerTaskTimeTracking::deserialize(old_tracking).unwrap_or_default();
            let new_tracking =
                AgentSchedulerTaskTimeTracking::deserialize(new_tracking).unwrap_or_default();
            add(
                Field::Estimate,
                old_tracking.estimate_seconds().map(Detail::DurationSeconds),
                new_tracking.estimate_seconds().map(Detail::DurationSeconds),
            );
            add(
                Field::RemainingEstimate,
                old_tracking.remaining_override_seconds().map(Detail::DurationSeconds),
                new_tracking.remaining_override_seconds().map(Detail::DurationSeconds),
            );
            add(
                Field::StartedAt,
                old_tracking.started_at_ms.map(Detail::Timestamp),
                new_tracking.started_at_ms.map(Detail::Timestamp),
            );
            add(
                Field::EndedAt,
                old_tracking.ended_at_ms.map(Detail::Timestamp),
                new_tracking.ended_at_ms.map(Detail::Timestamp),
            );
        }
    }
    changes.extend(content_change(Field::Description, &old["prompt"], &new["prompt"]));
    for (field, key) in [(Field::IssueLinks, "issue_links"), (Field::PullRequests, "pull_requests")] {
        let old_items = old_collaboration[key].as_array().map(Vec::as_slice).unwrap_or_default();
        let new_items = new_collaboration[key].as_array().map(Vec::as_slice).unwrap_or_default();
        // Compare entries without copying URLs, titles or notes into history.
        if old_items.iter().any(|item| !new_items.contains(item)) {
            changes.push(Change { field: field.clone(), from: Some(Detail::Content), to: None });
        }
        if new_items.iter().any(|item| !old_items.contains(item)) {
            changes.push(Change { field, from: None, to: Some(Detail::Content) });
        }
    }

    for (catalog, fields) in [
        (TASK_LABELS_META_KEY, [(Field::Labels, TASK_LABEL_IDS_METADATA_KEY)].as_slice()),
        (TASK_MODULES_META_KEY, [(Field::Modules, TASK_MODULE_IDS_METADATA_KEY)].as_slice()),
        (
            TASK_RELEASES_META_KEY,
            [
                (Field::AffectedVersions, TASK_AFFECTED_VERSION_IDS_METADATA_KEY),
                (Field::Releases, TASK_RELEASE_IDS_METADATA_KEY),
            ]
            .as_slice(),
        ),
    ] {
        let mut selected = fields
            .iter()
            .filter_map(|(field, key)| {
                let from = ids(&old[*key]);
                let to = ids(&new[*key]);
                (from != to).then_some((field, from, to))
            })
            .peekable();
        if selected.peek().is_none() {
            continue;
        }
        let stored = load_directory(catalog)?;
        let directory = match catalog {
            TASK_MODULES_META_KEY => parse_directory::<AgentSchedulerTaskModuleDto>(stored)?
                .into_iter()
                .map(|module| module.definition)
                .collect(),
            TASK_RELEASES_META_KEY => parse_directory::<AgentSchedulerTaskReleaseDto>(stored)?
                .into_iter()
                .map(|release| release.definition)
                .collect(),
            _ => parse_directory::<AgentSchedulerTaskLabelDto>(stored)?,
        };
        changes.extend(
            selected.map(|(field, from, to)| catalog_change(field.clone(), from, to, &directory)),
        );
    }

    let (old_properties, new_properties) =
        (&old[TASK_PROPERTY_VALUES_METADATA_KEY], &new[TASK_PROPERTY_VALUES_METADATA_KEY]);
    if old_properties != new_properties {
        for property in parse_directory::<AgentSchedulerTaskPropertyDto>(load_directory(
            TASK_PROPERTIES_META_KEY,
        )?)? {
            let (from, to) = (&old_properties[&property.id], &new_properties[&property.id]);
            if from != to {
                let (from, to) = (property_value(from, &property), property_value(to, &property));
                if from != to || from == Some(Detail::Content) {
                    changes.push(Change { from, to, field: Field::CustomProperty(property.name) });
                }
            }
        }
    }
    Ok(changes)
}

fn text(value: &Value) -> Option<Detail> {
    value.as_str().filter(|value| !value.is_empty()).map(|value| Detail::Text(value.to_owned()))
}

fn content_change(field: Field, from: &Value, to: &Value) -> Option<Change> {
    // Record the edit without preserving arbitrary text or URLs in the history.
    let present = |value: &Value| {
        (value.as_str().is_some_and(|text| !text.trim().is_empty())
            || value.as_array().is_some_and(|items| !items.is_empty()))
        .then_some(Detail::Content)
    };
    let (before, after) = (present(from), present(to));
    (from != to && (before.is_some() || after.is_some())).then_some(Change {
        field,
        from: before,
        to: after,
    })
}

fn number(value: &Value) -> Option<Detail> {
    value.as_u64().map(|value| Detail::Text(value.to_string()))
}

fn color(value: &Value) -> Option<Detail> {
    let [red, green, blue] = <[u8; 3]>::deserialize(value).ok()?;
    Some(Detail::Text(format!("#{red:02X}{green:02X}{blue:02X}")))
}

fn resolution(metadata: &Value) -> Option<Detail> {
    let resolution =
        AgentSchedulerTaskResolution::deserialize(&metadata[TASK_RESOLUTION_METADATA_KEY])
            .unwrap_or_else(|_| {
                metadata[TASK_RESOLVED_METADATA_KEY].as_bool().unwrap_or(false).into()
            });
    Some(Detail::Resolution(resolution))
}

fn ids(value: &Value) -> Vec<&str> {
    let mut ids: Vec<_> =
        value.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn list(values: Vec<String>) -> Option<Detail> {
    (!values.is_empty()).then_some(Detail::List(values))
}

fn catalog_change(
    field: Field,
    from: Vec<&str>,
    to: Vec<&str>,
    directory: &[AgentSchedulerTaskLabelDto],
) -> Change {
    let names = |ids: Vec<&str>| {
        list(
            ids.into_iter()
                .map(|id| {
                    directory
                        .iter()
                        .find(|entry| entry.id == id)
                        .map_or_else(|| id.to_owned(), |entry| entry.name.clone())
                })
                .collect(),
        )
    };
    Change { field, from: names(from), to: names(to) }
}

fn property_value(value: &Value, property: &AgentSchedulerTaskPropertyDto) -> Option<Detail> {
    use AgentSchedulerTaskPropertyValue as Property;

    let option_name = |id: String| {
        property
            .options
            .iter()
            .find(|option| option.id == id)
            .map_or(id, |option| option.name.clone())
    };
    match Property::deserialize(value).ok()? {
        Property::Number(value) | Property::Date(value) | Property::Member(value) => {
            Some(Detail::Text(value))
        }
        Property::MultiMember(values) => list(values),
        Property::Checkbox(value) => Some(Detail::Flag(value)),
        Property::SingleSelect(id) => Some(Detail::Text(option_name(id))),
        Property::MultiSelect(ids) => list(ids.into_iter().map(option_name).collect()),
        // Free-form contents and URLs can carry credentials or other sensitive text.
        Property::Text(value) | Property::Link(value) => {
            (!value.trim().is_empty()).then_some(Detail::Content)
        }
        Property::TextList(values) | Property::LinkList(values) => {
            (!values.is_empty()).then_some(Detail::Content)
        }
    }
}
