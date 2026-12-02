//! Maintains the persisted release time of a finite task.

use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Datelike, SecondsFormat, Utc};

use crate::state_machine::{AgentTaskKind, AgentTaskStatus};
use crate::store::tasks::{NewAgentTask, StoredAgentTask};

pub const SCHEDULE_KIND: &str = "at";

pub fn normalize_timestamp(timestamp: &str) -> Result<String> {
    let timestamp = parse_timestamp(timestamp)?;
    ensure!(
        (0..=9999).contains(&timestamp.year()),
        "scheduled time is outside the supported calendar range"
    );
    Ok(format_timestamp(timestamp))
}

pub fn validate_new(task: &NewAgentTask) -> Result<()> {
    if task.kind == AgentTaskKind::Finite && task.schedule.as_deref() == Some(SCHEDULE_KIND) {
        ensure!(
            matches!(task.status, AgentTaskStatus::Draft | AgentTaskStatus::Queued),
            "scheduled tasks require a nonterminal workflow status"
        );
        let timestamp = task.next_scheduled_at.as_deref().context("missing scheduled time")?;
        ensure!(parse_timestamp(timestamp)? > Utc::now(), "scheduled time must be in the future");
    }
    Ok(())
}

pub fn scheduled_at(task: &StoredAgentTask) -> Option<&str> {
    if task.kind == AgentTaskKind::Finite && task.schedule.as_deref() == Some(SCHEDULE_KIND) {
        task.next_scheduled_at.as_deref()
    } else {
        None
    }
}

pub(crate) fn allows_dispatch(task: &StoredAgentTask) -> bool {
    scheduled_at(task)
        .is_none_or(|timestamp| parse_timestamp(timestamp).is_ok_and(|time| time <= Utc::now()))
}

pub(crate) fn format_timestamp(timestamp: DateTime<Utc>) -> String {
    timestamp.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn parse_timestamp(timestamp: &str) -> Result<DateTime<Utc>> {
    Ok(DateTime::parse_from_rfc3339(timestamp.trim())
        .context("scheduled time must be an RFC3339 timestamp with a timezone")?
        .with_timezone(&Utc))
}
