mod biweekly;
pub mod input;

use super::Schedule;
use anyhow::{Context, Result};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use cron::Schedule as CronExprSchedule;
use std::str::FromStr;

pub fn next_run_for_schedule(schedule: &Schedule, from: DateTime<Utc>) -> Result<DateTime<Utc>> {
    next_occurrence_for_schedule(schedule, from)?.with_context(|| match schedule {
        Schedule::Cron { expr, .. } => format!("No future occurrence for expression: {expr}"),
        _ => "No future occurrence for schedule".to_string(),
    })
}

pub fn next_occurrence_for_schedule(
    schedule: &Schedule,
    from: DateTime<Utc>,
) -> Result<Option<DateTime<Utc>>> {
    match schedule {
        Schedule::Cron { expr, tz } => {
            let normalized = normalize_expression(expr)?;

            let cron = CronExprSchedule::from_str(&normalized)
                .with_context(|| format!("Invalid cron expression: {expr}"))?;

            if let Some(tz_name) = tz {
                let timezone = runtime_time::zones::NamedTimeZone::from_str(tz_name)
                    .with_context(|| format!("Invalid IANA timezone: {tz_name}"))?;

                let localized_from = from.with_timezone(&timezone);

                let next_local = cron.after(&localized_from).next();

                Ok(next_local.map(|next| next.with_timezone(&Utc)))
            } else {
                Ok(cron.after(&from).next())
            }
        }
        Schedule::Biweekly { anchor_date, weekdays, hour, minute, timezone } => {
            biweekly::next_run(*anchor_date, weekdays, *hour, *minute, timezone, from).map(Some)
        }
        Schedule::At { at } => {
            Ok(Some(*at))
        }
        Schedule::Every { every_ms } => {
            if *every_ms == 0 {
                anyhow::bail!("Invalid schedule: every_ms must be > 0");
            }

            let ms = i64::try_from(*every_ms).context("every_ms is too large")?;
            let delta = ChronoDuration::milliseconds(ms);

            from.checked_add_signed(delta)
                .map(Some)
                .ok_or_else(|| anyhow::anyhow!("every_ms overflowed DateTime"))
        }
    }
}

pub fn validate_schedule(schedule: &Schedule, now: DateTime<Utc>) -> Result<()> {
    match schedule {
        Schedule::Cron { expr, .. } => {
            let _ = normalize_expression(expr)?;
            let _ = next_run_for_schedule(schedule, now)?;
            Ok(())
        }
        Schedule::Biweekly { .. } => {
            next_run_for_schedule(schedule, now)?;
            Ok(())
        }
        Schedule::At { at } => {
            if *at <= now {
                anyhow::bail!("Invalid schedule: 'at' must be in the future");
            }
            Ok(())
        }
        Schedule::Every { every_ms } => {
            if *every_ms == 0 {
                anyhow::bail!("Invalid schedule: every_ms must be > 0");
            }
            Ok(())
        }
    }
}

pub fn schedule_cron_expression(schedule: &Schedule) -> Option<String> {
    match schedule {
        Schedule::Cron { expr, .. } => Some(expr.clone()),
        _ => None,
    }
}

pub fn normalize_expression(expression: &str) -> Result<String> {
    let expression = expression.trim();

    let field_count = expression.split_whitespace().count();

    match field_count {
        5 => Ok(format!("0 {expression}")),

        6 | 7 => Ok(expression.to_string()),

        _ => anyhow::bail!(
            "Invalid cron expression: {expression} (expected 5, 6, or 7 fields, got {field_count})"
        ),
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;


#[cfg(test)]
mod biweekly_tests;
