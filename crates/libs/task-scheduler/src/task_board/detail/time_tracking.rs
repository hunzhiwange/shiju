use anyhow::{Context, Result, ensure};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskRemainingAdjustment as Adjustment,
    AgentSchedulerTaskTimeTracking as Tracking, AgentSchedulerTaskWorkLog as WorkLog,
    AgentSchedulerTaskWorkLogChange as LogChange, duration_seconds, split_duration_seconds,
    split_optional_duration_seconds,
};
use vw_api_transport::TimestampMs;

pub(super) fn record_run_work_log(
    tracking: &mut Tracking,
    run_id: &crate::domain::RunId,
    timing: &session_port::chat_stream::SchedulerLlmTiming,
    now: TimestampMs,
) -> Result<Option<String>> {
    if tracking.work_logs.iter().any(|log| log.agent_run_id.as_deref() == Some(run_id.as_str())) {
        return Ok(None);
    }
    validate_timestamp(timing.started_at_ms)?;
    let (spent_minutes, spent_second_remainder) =
        split_duration_seconds(timing.elapsed_ms.div_ceil(1_000).max(1));
    let id = format!("agent-run-work-{}", uuid::Uuid::new_v4().simple());
    tracking.revision = next_revision(tracking.revision)?;
    tracking.work_logs.push(WorkLog {
        id: id.clone(),
        revision: 1,
        author: timing.agent.clone(),
        agent_run_id: Some(run_id.as_str().to_owned()),
        reply_comment_id: None,
        started_at_ms: timing.started_at_ms,
        spent_minutes,
        spent_second_remainder,
        description: String::new(),
        created_at_ms: now,
        edited_at_ms: None,
        can_manage: false,
    });
    Ok(Some(id))
}

pub(super) fn configure(
    tracking: &mut Tracking,
    expected_revision: u32,
    started_at_ms: Option<TimestampMs>,
    ended_at_ms: Option<TimestampMs>,
    estimate_seconds: Option<u64>,
    remaining_seconds_override: Option<u64>,
) -> Result<()> {
    ensure!(
        tracking.revision == expected_revision,
        "task time tracking has changed; refresh and try again"
    );
    for timestamp in [started_at_ms, ended_at_ms].into_iter().flatten() {
        validate_timestamp(timestamp)?;
    }
    if let (Some(start), Some(end)) = (started_at_ms, ended_at_ms) {
        ensure!(start.0 <= end.0, "task end time must not precede its start time");
    }
    tracking.revision = next_revision(tracking.revision)?;
    tracking.started_at_ms = started_at_ms;
    tracking.ended_at_ms = ended_at_ms;
    (tracking.estimate_minutes, tracking.estimate_second_remainder) =
        split_optional_duration_seconds(estimate_seconds);
    (tracking.remaining_minutes_override, tracking.remaining_second_remainder) =
        split_optional_duration_seconds(remaining_seconds_override);
    Ok(())
}

pub(super) fn save_log(
    tracking: &mut Tracking,
    author: &str,
    change: LogChange,
    now: TimestampMs,
) -> Result<bool> {
    save_log_with_source(tracking, author, change, None, now)
}

pub(super) fn record_reply_work_log(
    tracking: &mut Tracking,
    author: &str,
    comment_id: &str,
    started_at_ms: TimestampMs,
    duration_ms: u64,
    now: TimestampMs,
) -> Result<()> {
    let (spent_minutes, spent_second_remainder) =
        split_duration_seconds(duration_ms.div_ceil(1_000).max(1));
    let change = LogChange {
        id: format!("reply-work-{}", uuid::Uuid::new_v4().simple()),
        expected_revision: None,
        started_at_ms,
        spent_minutes,
        spent_second_remainder,
        description: String::new(),
        remaining: Adjustment::Auto,
    };
    save_log_with_source(tracking, author, change, Some(comment_id), now)?;
    Ok(())
}

fn save_log_with_source(
    tracking: &mut Tracking,
    author: &str,
    change: LogChange,
    reply_comment_id: Option<&str>,
    now: TimestampMs,
) -> Result<bool> {
    validate_log_id(&change.id)?;
    validate_timestamp(change.started_at_ms)?;
    let spent = checked_seconds(change.spent_minutes, change.spent_second_remainder)?;
    ensure!(spent > 0, "work log duration must be positive");
    let description = change.description.trim();
    ensure!(description.chars().count() <= 4000, "work log description is too long");

    let existing = tracking.work_logs.iter().position(|log| log.id == change.id);
    let (previous_spent, revision, created_at_ms, edited_at_ms) = match existing {
        Some(index) => {
            let log = &tracking.work_logs[index];
            ensure!(log.agent_run_id.is_none(), "AI work logs cannot be edited manually");
            ensure!(log.author == author, "only the author can edit this work log");
            if change.expected_revision.is_none() {
                ensure!(
                    log.started_at_ms == change.started_at_ms
                        && log.spent_seconds() == spent
                        && log.description == description,
                    "work log ID already exists"
                );
                return Ok(false);
            }
            ensure!(
                change.expected_revision == Some(log.revision),
                "work log has changed; refresh and try again"
            );
            (log.spent_seconds(), next_revision(log.revision)?, log.created_at_ms, Some(now))
        }
        None => {
            ensure!(change.expected_revision.is_none(), "work log not found on this task");
            // Reply logs are bounded by the number of comment turns.
            ensure!(reply_comment_id.is_some() || tracking.work_logs.iter()
                .filter(|log| log.agent_run_id.is_none()).count() < 1000, "task work log limit reached");
            (0, 1, now, None)
        }
    };
    let remaining = match change.remaining {
        Adjustment::Auto => tracking.remaining_override_seconds().map(|remaining| {
            if spent >= previous_spent {
                remaining.saturating_sub(spent - previous_spent)
            } else {
                remaining.saturating_add(previous_spent - spent)
            }
        }),
        Adjustment::Keep => tracking.remaining_seconds(),
        Adjustment::Set { minutes, second_remainder } => {
            Some(checked_seconds(minutes, second_remainder)?)
        }
        Adjustment::Reduce { minutes, second_remainder } => {
            let reduction = checked_seconds(minutes, second_remainder)?;
            Some(tracking.remaining_seconds().unwrap_or_default().saturating_sub(reduction))
        }
    };

    if existing.is_some_and(|index| {
        let log = &tracking.work_logs[index];
        log.started_at_ms == change.started_at_ms
            && log.spent_seconds() == spent
            && log.description == description
            && tracking.remaining_override_seconds() == remaining
    }) {
        return Ok(false);
    }

    let revision_after_save = next_revision(tracking.revision)?;
    let log = WorkLog {
        id: change.id,
        revision,
        author: author.to_owned(),
        agent_run_id: None,
        reply_comment_id: existing
            .and_then(|index| tracking.work_logs[index].reply_comment_id.clone())
            .or_else(|| reply_comment_id.map(str::to_owned)),
        started_at_ms: change.started_at_ms,
        spent_minutes: change.spent_minutes,
        spent_second_remainder: change.spent_second_remainder,
        description: description.to_owned(),
        created_at_ms,
        edited_at_ms,
        can_manage: false,
    };
    if let Some(index) = existing {
        tracking.work_logs[index] = log;
    } else {
        tracking.work_logs.push(log);
    }
    (tracking.remaining_minutes_override, tracking.remaining_second_remainder) =
        split_optional_duration_seconds(remaining);
    tracking.revision = revision_after_save;
    Ok(true)
}

pub(super) fn delete_log(
    tracking: &mut Tracking,
    author: &str,
    id: &str,
    expected_revision: u32,
) -> Result<bool> {
    validate_log_id(id)?;
    let Some(index) = tracking.work_logs.iter().position(|log| log.id == id) else {
        // Retried deletes preserve the tracking state once the entry is gone.
        return Ok(false);
    };
    let log = &tracking.work_logs[index];
    ensure!(log.agent_run_id.is_none(), "AI work logs cannot be deleted manually");
    ensure!(log.author == author, "only the author can delete this work log");
    ensure!(
        log.revision == expected_revision,
        "work log has changed; refresh and try again"
    );
    tracking.revision = next_revision(tracking.revision)?;
    tracking.work_logs.remove(index);
    Ok(true)
}

pub(super) fn optional_seconds(minutes: Option<u32>, second_remainder: u8) -> Result<Option<u64>> {
    ensure!(minutes.is_some() || second_remainder == 0, "duration minutes are missing");
    minutes.map(|minutes| checked_seconds(minutes, second_remainder)).transpose()
}

fn checked_seconds(minutes: u32, second_remainder: u8) -> Result<u64> {
    ensure!(second_remainder < 60, "duration second remainder must be less than 60");
    Ok(duration_seconds(minutes, second_remainder))
}

fn validate_log_id(id: &str) -> Result<()> {
    ensure!(
        !id.is_empty()
            && id.len() <= 80
            && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'),
        "invalid work log ID"
    );
    Ok(())
}

fn validate_timestamp(timestamp: TimestampMs) -> Result<()> {
    ensure!(
        chrono::DateTime::from_timestamp_millis(timestamp.0)
            .is_some_and(|time| (1..=9999).contains(&chrono::Datelike::year(&time))),
        "invalid task work time"
    );
    Ok(())
}

fn next_revision(revision: u32) -> Result<u32> {
    revision.checked_add(1).context("task time tracking revision limit reached")
}

#[cfg(test)]
#[path = "time_tracking_tests.rs"]
mod tests;
