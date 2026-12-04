use std::collections::HashMap;

use super::projection::{
    bool_field, current_timestamp_ms, task_board_status_category_from_metadata, task_is_archived,
};
use task_scheduler::engine::dispatch::load_dispatch_workflow;
use task_scheduler::store::AgentSchedulerStore;
use task_scheduler::task_board::task_board_status_key;
use task_scheduler_core::domain::AgentSchedulerContext;
use vw_api_agent_scheduler::{
    AgentSchedulerProjectProgressHistory, AgentSchedulerProjectProgressPoint,
};
use vw_api_task::{TaskPoolStatus, TaskPoolWorkflowStatusCategoryDto as Category};
use vw_api_transport::common::TimestampMs;

const DAY_MS: i64 = 86_400_000;
const HISTORY_DAYS: i64 = 364;
const FORECAST_LOOKBACK_DAYS: i64 = 28;
const MAX_FORECAST_DAYS: i64 = 365;

pub(super) fn load(
    store: &AgentSchedulerStore,
    context: &AgentSchedulerContext,
    utc_offset_minutes: i16,
) -> anyhow::Result<AgentSchedulerProjectProgressHistory> {
    let workflow = load_dispatch_workflow(store, context)?;
    let tasks = store.list_task_board_tasks(context, Default::default())?;
    let tasks: Vec<_> = tasks
        .iter()
        .filter(|task| {
            !task_is_archived(task)
                && bool_field(&task.metadata, "task_board.deleted") != Some(true)
        })
        .collect();
    let offset_ms = i64::from(utc_offset_minutes) * 60_000;
    let calendar_day = |ms: i64| ms.saturating_add(offset_ms).div_euclid(DAY_MS);
    let now = current_timestamp_ms();
    let today = calendar_day(now.0);
    let first_day = tasks
        .iter()
        .map(|task| calendar_day(task.created_at_ms.0))
        .min()
        .unwrap_or(today)
        .clamp(today - HISTORY_DAYS, today);
    let interval = if today - first_day > FORECAST_LOOKBACK_DAYS { 7 } else { 1 };
    let mut points: Vec<_> = (first_day..today)
        .step_by(interval)
        .chain([today])
        .map(|day| AgentSchedulerProjectProgressPoint {
            day_ms: TimestampMs(day * DAY_MS),
            scope: 0,
            started: 0,
            completed: 0,
        })
        .collect();

    let workflow_categories: HashMap<_, _> =
        workflow.statuses.iter().map(|status| (status.key.as_str(), status.category)).collect();
    let workflow_category = |key: &str| {
        workflow_categories
            .get(TaskPoolStatus::canonical_status_key(key, Some(&workflow.id)))
            .copied()
    };
    let mut transitions: HashMap<String, Vec<(TimestampMs, Category)>> = HashMap::new();
    if first_day < today {
        let first_sample_end = TimestampMs((first_day + 1) * DAY_MS - offset_ms);
        for change in store.list_task_status_changes_since(context, first_sample_end)? {
            if let Some(category) = workflow_category(change.from_status_key.as_str())
                .or_else(|| legacy_category(&change.from_status_key))
                .or_else(|| change.from_runtime_status.as_deref().and_then(legacy_category))
            {
                transitions
                    .entry(change.task_id)
                    .or_default()
                    .push((change.timestamp_ms, category));
            }
        }
    }

    // Use the tasks on this board today and rewind their recorded workflow changes.
    for task in tasks {
        let key = task_board_status_key(task);
        let current = workflow_category(key.as_str())
            .or_else(|| task_board_status_category_from_metadata(&task.metadata))
            .or_else(|| legacy_category(task.status.as_str()))
            .unwrap_or(Category::Unstarted);
        let changes = transitions.get(task.id.as_str()).map_or(&[][..], Vec::as_slice);
        for point in &mut points {
            let category = if point.day_ms.0 == today * DAY_MS {
                current
            } else {
                let sample_end = TimestampMs(point.day_ms.0 + DAY_MS - offset_ms);
                if task.created_at_ms >= sample_end {
                    continue;
                }
                let next_change = changes.partition_point(|(at, _)| *at < sample_end);
                changes.get(next_change).map_or(current, |(_, category)| *category)
            };
            match category {
                Category::Closed => continue,
                Category::Done => point.completed += 1,
                Category::Started => point.started += 1,
                Category::Unstarted => {}
            }
            point.scope += 1;
        }
    }

    Ok(AgentSchedulerProjectProgressHistory {
        estimated_completion_day_ms: estimate_completion(&points),
        points,
    })
}

fn legacy_category(key: &str) -> Option<Category> {
    match key {
        "pool" | "pending" | "draft" | "queued" => Some(Category::Unstarted),
        "completed" => Some(Category::Done),
        "cancelled" | "archived" => Some(Category::Closed),
        "planning" | "assigned" | "dispatched" | "acknowledged" | "active" | "running"
        | "code_complete" | "code_review" | "pr_submitted" | "submitted" | "revision"
        | "blocked" | "paused" | "failed" => Some(Category::Started),
        _ => None,
    }
}

fn estimate_completion(points: &[AgentSchedulerProjectProgressPoint]) -> Option<TimestampMs> {
    let (latest, earlier) = points.split_last()?;
    let remaining = latest.scope - latest.completed;
    let cutoff = latest.day_ms.0 - FORECAST_LOOKBACK_DAYS * DAY_MS;
    let base =
        earlier.iter().rev().find(|point| point.day_ms.0 <= cutoff).or_else(|| earlier.first())?;
    let elapsed_days = (latest.day_ms.0 - base.day_ms.0) / DAY_MS;
    let completed = latest.completed.checked_sub(base.completed)?;
    if remaining == 0 || completed == 0 || elapsed_days < 7 {
        return None;
    }
    let days = (remaining as f64 * elapsed_days as f64 / completed as f64).ceil() as i64;
    (days <= MAX_FORECAST_DAYS).then(|| TimestampMs(latest.day_ms.0 + days * DAY_MS))
}
