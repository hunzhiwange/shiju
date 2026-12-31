use std::{
    collections::{BTreeMap, BTreeSet},
    str::FromStr,
};

use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, params_from_iter};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use {vw_api_transport::id::ProjectScope, vw_api_usage::*};

use super::{
    retention::{UsageDailyRollup, UsageRollupDimensions, load_daily_rollups_filtered},
    store::{StoredUsageRecord, append_usage_record_filter_sql},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageSummary {
    pub counts: UsageRequestCounts,
    pub succeeded_requests: u64,
    pub failed_requests: u64,
    pub cancelled_requests: u64,
    pub unknown_status_requests: u64,
    pub known_cost_usd: String,
    pub token_groups: Vec<UsageTokens>,
    pub requests_without_tokens: u64,
    pub first_usage_date: Option<UsageUnixSeconds>,
}

impl Default for UsageSummary {
    fn default() -> Self {
        Self {
            counts: UsageRequestCounts {
                total_requests: 0,
                billable_requests: 0,
                unknown_cost_requests: 0,
            },
            succeeded_requests: 0,
            failed_requests: 0,
            cancelled_requests: 0,
            unknown_status_requests: 0,
            known_cost_usd: "0".into(),
            token_groups: Vec::new(),
            requests_without_tokens: 0,
            first_usage_date: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageSummaryError {
    InvalidInput,
    StorageUnavailable,
    ArchivePrecisionUnavailable,
}
impl std::fmt::Display for UsageSummaryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for UsageSummaryError {}
type Result<T> = std::result::Result<T, UsageSummaryError>;
fn storage<E>(_: E) -> UsageSummaryError {
    UsageSummaryError::StorageUnavailable
}
fn add(a: &mut u64, b: u64) -> Result<()> {
    *a = a.checked_add(b).ok_or(UsageSummaryError::StorageUnavailable)?;
    Ok(())
}

#[derive(Default)]
pub(super) struct SummaryAccumulator {
    summary: UsageSummary,
    known_cost: Decimal,
}

impl SummaryAccumulator {
    pub(super) fn accumulate(&mut self, value: &UsageDailyRollup) -> Result<()> {
        if value.unknown_cost_requests > value.request_count {
            return Err(UsageSummaryError::StorageUnavailable);
        }
        add(&mut self.summary.counts.total_requests, value.request_count)?;
        if value.dimensions.billable {
            add(&mut self.summary.counts.billable_requests, value.request_count)?;
        }
        add(&mut self.summary.counts.unknown_cost_requests, value.unknown_cost_requests)?;
        let count = match value.dimensions.status {
            UsageRequestStatus::Succeeded => &mut self.summary.succeeded_requests,
            UsageRequestStatus::Failed => &mut self.summary.failed_requests,
            UsageRequestStatus::Cancelled => &mut self.summary.cancelled_requests,
            UsageRequestStatus::Unknown => &mut self.summary.unknown_status_requests,
        };
        add(count, value.request_count)?;
        let amount = Decimal::from_str(&value.known_cost_usd).map_err(storage)?;
        if amount < Decimal::ZERO {
            return Err(UsageSummaryError::StorageUnavailable);
        }
        self.known_cost =
            self.known_cost.checked_add(amount).ok_or(UsageSummaryError::StorageUnavailable)?;
        let day = value.dimensions.day_unix_seconds;
        if self.summary.first_usage_date.is_none_or(|old| day < old.0) {
            self.summary.first_usage_date = Some(UsageUnixSeconds(day));
        }
        let Some(tokens) = &value.tokens else {
            return add(&mut self.summary.requests_without_tokens, value.request_count);
        };
        let same_shape = |t: &&mut UsageTokens| {
            t.input_semantics == tokens.input_semantics
                && t.reasoning_semantics == tokens.reasoning_semantics
                && [
                    t.input,
                    t.output,
                    t.reasoning,
                    t.cache_read,
                    t.cache_creation,
                    t.cache_creation_1h,
                ]
                .map(|v| v.is_some())
                    == [
                        tokens.input,
                        tokens.output,
                        tokens.reasoning,
                        tokens.cache_read,
                        tokens.cache_creation,
                        tokens.cache_creation_1h,
                    ]
                    .map(|v| v.is_some())
        };
        if let Some(sum) = self.summary.token_groups.iter_mut().find(same_shape) {
            for (sum, value) in [
                (&mut sum.input, tokens.input),
                (&mut sum.output, tokens.output),
                (&mut sum.reasoning, tokens.reasoning),
                (&mut sum.cache_read, tokens.cache_read),
                (&mut sum.cache_creation, tokens.cache_creation),
                (&mut sum.cache_creation_1h, tokens.cache_creation_1h),
            ] {
                if let (Some(sum), Some(value)) = (sum.as_mut(), value) {
                    add(sum, value)?;
                }
            }
        } else {
            self.summary.token_groups.push(tokens.clone());
        }
        Ok(())
    }

    pub(super) fn into_summary(mut self) -> UsageSummary {
        self.summary.known_cost_usd = self.known_cost.normalize().to_string();
        self.summary
    }
}

fn source_matches(source: &UsageSourceRef, filter: &UsageFilter) -> bool {
    filter.app.as_ref().is_none_or(|app| app == &source.app)
        && filter.source_kind.is_none_or(|kind| kind == source.kind)
        && filter
            .native_session_id
            .as_ref()
            .is_none_or(|id| source.native_session_id.as_ref() == Some(id))
}
fn matches(d: &UsageRollupDimensions, f: &UsageFilter) -> bool {
    f.provider.as_ref().is_none_or(|v| v == &d.provider)
        && f.request_model.as_ref().is_none_or(|v| d.models.request_model.as_ref() == Some(v))
        && f.response_model.as_ref().is_none_or(|v| d.models.response_model.as_ref() == Some(v))
        && f.pricing_model.as_ref().is_none_or(|v| d.models.pricing_model.as_ref() == Some(v))
        && f.status.is_none_or(|v| v == d.status)
        && f.billable.is_none_or(|v| v == d.billable)
        && ((f.app.is_none() && f.source_kind.is_none() && f.native_session_id.is_none())
            || d.sources.iter().any(|s| source_matches(s, f)))
}
fn in_range(d: &UsageRollupDimensions, r: &UsageResolvedRange) -> Result<bool> {
    let start = r.start_unix_seconds.map(|v| v.0);
    let end = r.end_unix_seconds.0;
    if let Some(at) = d.started_at_unix_seconds {
        return Ok(start.is_none_or(|s| at >= s) && at < end);
    }
    let day = d.day_unix_seconds;
    let next = day.checked_add(86400).ok_or(UsageSummaryError::StorageUnavailable)?;
    if start.is_some_and(|s| s >= next) || end <= day {
        return Ok(false);
    }
    if start.is_some_and(|s| s > day) || end < next {
        return Err(UsageSummaryError::ArchivePrecisionUnavailable);
    }
    Ok(true)
}

fn record_to_rollup(id: &str, r: UsageRecord) -> Result<UsageDailyRollup> {
    if r.id != id {
        return Err(UsageSummaryError::StorageUnavailable);
    }
    let (known_cost_usd, unknown_cost_requests) = match (r.cost.source, r.cost.amount_usd) {
        (UsageCostSource::Unknown, None) => ("0".into(), 1),
        (UsageCostSource::Unknown, Some(_)) | (_, None) => {
            return Err(UsageSummaryError::StorageUnavailable);
        }
        (_, Some(amount)) => (amount, 0),
    };
    Ok(UsageDailyRollup {
        dimensions: UsageRollupDimensions {
            day_unix_seconds: r
                .started_at_unix_seconds
                .0
                .div_euclid(86400)
                .checked_mul(86400)
                .ok_or(UsageSummaryError::StorageUnavailable)?,
            started_at_unix_seconds: Some(r.started_at_unix_seconds.0),
            provider: r.provider,
            sources: r.sources,
            models: r.models,
            status: r.status,
            billable: r.billable,
            cost_source: r.cost.source,
            token_shape: None,
        },
        request_count: 1,
        tokens: r.tokens,
        known_cost_usd,
        unknown_cost_requests,
    })
}

fn visit_matching(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    range: &UsageResolvedRange,
    filter: &UsageFilter,
    mut visit: impl FnMut(UsageDailyRollup) -> Result<()>,
) -> Result<()> {
    if host.trim().is_empty()
        || host.contains('\0')
        || range.start_unix_seconds.is_some_and(|s| s.0 >= range.end_unix_seconds.0)
    {
        return Err(UsageSummaryError::InvalidInput);
    }
    let key = serde_json::to_string(&(scope, host)).map_err(storage)?;
    let tx = connection.unchecked_transaction().map_err(storage)?;

    let rollups = load_daily_rollups_filtered(
        &tx,
        scope,
        host,
        range.start_unix_seconds.map(|v| v.0),
        range.end_unix_seconds.0,
        false,
        filter,
    )
    .map_err(storage)?;
    for value in rollups {
        if matches(&value.dimensions, filter) && in_range(&value.dimensions, range)? {
            visit(value)?;
        }
    }

    {
        let mut sql =
            String::from("SELECT record_id, payload_json FROM usage_records WHERE scope_key = ?");
        let mut params = vec![SqlValue::Text(key)];
        append_usage_record_filter_sql(
            &mut sql,
            &mut params,
            None,
            range.start_unix_seconds.map(|v| v.0),
            Some((range.end_unix_seconds.0, false)),
            filter,
            false,
        );
        let mut stmt = tx.prepare_cached(&sql).map_err(storage)?;
        let mut rows = stmt.query(params_from_iter(params.iter())).map_err(storage)?;
        while let Some(row) = rows.next().map_err(storage)? {
            let id = row.get_ref(0).map_err(storage)?.as_str().map_err(storage)?;
            let payload = row.get_ref(1).map_err(storage)?.as_str().map_err(storage)?;
            let stored: StoredUsageRecord = serde_json::from_str(payload).map_err(storage)?;
            let value = record_to_rollup(id, stored.record)?;
            if matches(&value.dimensions, filter) && in_range(&value.dimensions, range)? {
                visit(value)?;
            }
        }
    }

    tx.commit().map_err(storage)?;
    Ok(())
}

pub(super) fn load(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    range: &UsageResolvedRange,
    filter: &UsageFilter,
) -> Result<Vec<UsageDailyRollup>> {
    let mut selected = Vec::new();
    visit_matching(connection, scope, host, range, filter, |value| {
        selected.push(value);
        Ok(())
    })?;
    Ok(selected)
}

pub fn get_usage_summary(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    range: &UsageResolvedRange,
    filter: &UsageFilter,
) -> Result<UsageSummary> {
    let mut accumulator = SummaryAccumulator::default();
    visit_matching(connection, scope, host, range, filter, |value| accumulator.accumulate(&value))?;
    Ok(accumulator.into_summary())
}

pub fn get_usage_summary_by_app(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    range: &UsageResolvedRange,
    filter: &UsageFilter,
) -> Result<BTreeMap<String, UsageSummary>> {
    let mut groups: BTreeMap<String, SummaryAccumulator> = BTreeMap::new();
    visit_matching(connection, scope, host, range, filter, |value| {
        let apps: BTreeSet<_> = value
            .dimensions
            .sources
            .iter()
            .filter(|s| source_matches(s, filter))
            .map(|s| s.app.clone())
            .collect();
        for app in apps {
            groups.entry(app).or_default().accumulate(&value)?;
        }
        Ok(())
    })?;
    Ok(groups.into_iter().map(|(app, acc)| (app, acc.into_summary())).collect())
}

pub fn get_session_usage_summary(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    range: &UsageResolvedRange,
    filter: &UsageFilter,
) -> Result<BTreeMap<(String, String), UsageSummary>> {
    let mut groups: BTreeMap<(String, String), SummaryAccumulator> = BTreeMap::new();
    visit_matching(connection, scope, host, range, filter, |value| {
        let sessions: BTreeSet<_> = value
            .dimensions
            .sources
            .iter()
            .filter(|s| source_matches(s, filter))
            .filter_map(|s| s.native_session_id.as_ref().map(|id| (s.app.clone(), id.clone())))
            .collect();
        for session in sessions {
            groups.entry(session).or_default().accumulate(&value)?;
        }
        Ok(())
    })?;
    Ok(groups.into_iter().map(|(session, acc)| (session, acc.into_summary())).collect())
}

pub fn get_first_usage_date(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    range: &UsageResolvedRange,
    filter: &UsageFilter,
) -> Result<Option<UsageUnixSeconds>> {
    Ok(get_usage_summary(connection, scope, host, range, filter)?.first_usage_date)
}
