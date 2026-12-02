use anyhow::{Context, Result, ensure};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskRemainingAdjustment as Adjustment,
    AgentSchedulerTaskTimeTracking as Tracking, AgentSchedulerTaskWorkLog as WorkLog,
    AgentSchedulerTaskWorkLogChange as LogChange,
};
use vw_api_transport::TimestampMs;

pub(super) fn configure(
    tracking: &mut Tracking,
    expected_revision: u32,
    started_at_ms: Option<TimestampMs>,
    ended_at_ms: Option<TimestampMs>,
    estimate_minutes: Option<u32>,
    remaining_minutes_override: Option<u32>,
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
    tracking.estimate_minutes = estimate_minutes;
    tracking.remaining_minutes_override = remaining_minutes_override;
    Ok(())
}

pub(super) fn save_log(
    tracking: &mut Tracking,
    author: &str,
    change: LogChange,
    now: TimestampMs,
) -> Result<()> {
    ensure!(
        !change.id.is_empty()
            && change.id.len() <= 80
            && change.id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'),
        "invalid work log ID"
    );
    validate_timestamp(change.started_at_ms)?;
    ensure!(change.spent_minutes > 0, "work log duration must be positive");
    let description = change.description.trim();
    ensure!(description.chars().count() <= 4000, "work log description is too long");

    let existing = tracking.work_logs.iter().position(|log| log.id == change.id);
    let (previous_spent, revision, created_at_ms, edited_at_ms) = match existing {
        Some(index) => {
            let log = &tracking.work_logs[index];
            ensure!(log.author == author, "only the author can edit this work log");
            if change.expected_revision.is_none() {
                ensure!(
                    log.started_at_ms == change.started_at_ms
                        && log.spent_minutes == change.spent_minutes
                        && log.description == description,
                    "work log ID already exists"
                );
                return Ok(());
            }
            ensure!(
                change.expected_revision == Some(log.revision),
                "work log has changed; refresh and try again"
            );
            (log.spent_minutes, next_revision(log.revision)?, log.created_at_ms, Some(now))
        }
        None => {
            ensure!(change.expected_revision.is_none(), "work log not found on this task");
            ensure!(tracking.work_logs.len() < 1000, "task work log limit reached");
            (0, 1, now, None)
        }
    };
    let remaining = match change.remaining {
        Adjustment::Auto => tracking.remaining_minutes_override.map(|remaining| {
            if change.spent_minutes >= previous_spent {
                remaining.saturating_sub(change.spent_minutes - previous_spent)
            } else {
                remaining.saturating_add(previous_spent - change.spent_minutes)
            }
        }),
        Adjustment::Keep => tracking.remaining_minutes(),
        Adjustment::Set { minutes } => Some(minutes),
        Adjustment::Reduce { minutes } => {
            let remaining =
                tracking.remaining_minutes().context("remaining work is not estimated")?;
            Some(remaining.saturating_sub(minutes))
        }
    };

    let revision_after_save = next_revision(tracking.revision)?;
    let log = WorkLog {
        id: change.id,
        revision,
        author: author.to_owned(),
        started_at_ms: change.started_at_ms,
        spent_minutes: change.spent_minutes,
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
    tracking.remaining_minutes_override = remaining;
    tracking.revision = revision_after_save;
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
