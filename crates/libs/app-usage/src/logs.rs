use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use {
    vw_api_transport::id::ProjectScope,
    vw_api_usage::*,
};

use super::{ranges::resolve_usage_range, store::StoredUsageRecord};

pub const MAX_USAGE_LOG_PAGE_SIZE: u32 = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageLogsError {
    InvalidInput,
    RevisionConflict,
    StorageUnavailable,
}
impl std::fmt::Display for UsageLogsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for UsageLogsError {}
fn storage(_: rusqlite::Error) -> UsageLogsError {
    UsageLogsError::StorageUnavailable
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageLogDetail {
    pub record: UsageRecord,
    pub status_code: Option<u16>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageSourceDistribution {
    pub app: String,
    pub kind: UsageSourceKind,
    pub counts: UsageRequestCounts,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageLogResult {
    pub page: UsagePage<UsageLogDetail>,
    pub counts: UsageRequestCounts,
    pub sources: Vec<UsageSourceDistribution>,
    pub status_codes: Vec<u16>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cursor {
    binding: String,
    range: UsageResolvedRange,
    snapshot: String,
    after_time: i64,
    after_id: String,
}

fn key(scope: &ProjectScope, host: &str) -> Result<String, UsageLogsError> {
    if host.trim().is_empty() || host.contains('\0') {
        return Err(UsageLogsError::InvalidInput);
    }
    serde_json::to_string(&(scope, host)).map_err(|_| UsageLogsError::InvalidInput)
}
fn digest(value: &impl Serialize) -> Result<String, UsageLogsError> {
    let bytes = serde_json::to_vec(value).map_err(|_| UsageLogsError::StorageUnavailable)?;
    Ok(hex::encode(Sha256::digest(bytes)))
}

pub fn effective_usage_log_filter(
    record: &UsageRecord,
    filter: &UsageFilter,
    range: &UsageResolvedRange,
) -> bool {
    let time = record.started_at_unix_seconds.0;
    range.start_unix_seconds.is_none_or(|start| time >= start.0)
        && time < range.end_unix_seconds.0
        && filter.provider.as_ref().is_none_or(|v| v == &record.provider)
        && filter.request_model.as_ref().is_none_or(|v| Some(v) == record.models.request_model.as_ref())
        && filter.response_model.as_ref().is_none_or(|v| Some(v) == record.models.response_model.as_ref())
        && filter.pricing_model.as_ref().is_none_or(|v| Some(v) == record.models.pricing_model.as_ref())
        && filter.status.is_none_or(|v| v == record.status)
        && filter.billable.is_none_or(|v| v == record.billable)
        && (filter.app.is_none() && filter.source_kind.is_none() && filter.native_session_id.is_none()
            || record.sources.iter().any(|source| source_matches(source, filter)))
}
fn source_matches(source: &UsageSourceRef, filter: &UsageFilter) -> bool {
    filter.app.as_ref().is_none_or(|v| v == &source.app)
        && filter.source_kind.is_none_or(|v| v == source.kind)
        && filter.native_session_id.as_ref().is_none_or(|v| Some(v) == source.native_session_id.as_ref())
}
fn detail(value: StoredUsageRecord) -> UsageLogDetail {
    let error_message = value.failure.map(|failure| match failure {
        super::store::UsageFailure::Upstream => "Upstream request failed",
        super::store::UsageFailure::Timeout => "Request timed out",
        super::store::UsageFailure::Cancelled => "Request cancelled",
        super::store::UsageFailure::PermissionDenied => "Request permission denied",
    }.to_owned());
    UsageLogDetail { record: value.record, status_code: value.status_code, error_message }
}
fn empty_counts() -> UsageRequestCounts {
    UsageRequestCounts { total_requests: 0, billable_requests: 0, unknown_cost_requests: 0 }
}
fn count(counts: &mut UsageRequestCounts, record: &UsageRecord) {
    counts.total_requests += 1;
    counts.billable_requests += u64::from(record.billable);
    counts.unknown_cost_requests += u64::from(record.cost.source == UsageCostSource::Unknown);
}

pub fn query_usage_logs(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    query: &UsageQuery,
    time_zone: &str,
    now: UsageUnixSeconds,
) -> Result<UsageLogResult, UsageLogsError> {
    query_usage_logs_inner(connection, scope, host, query, time_zone, now, None)
}

pub fn query_usage_log_page(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    query: &UsageQuery,
    time_zone: &str,
    now: UsageUnixSeconds,
    page: u64,
) -> Result<UsageLogResult, UsageLogsError> {
    if page == 0 || query.cursor.is_some() {
        return Err(UsageLogsError::InvalidInput);
    }
    query_usage_logs_inner(connection, scope, host, query, time_zone, now, Some(page))
}

fn query_usage_logs_inner(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    query: &UsageQuery,
    time_zone: &str,
    now: UsageUnixSeconds,
    page: Option<u64>,
) -> Result<UsageLogResult, UsageLogsError> {
    let scope_key = key(scope, host)?;
    let limit = query.limit.unwrap_or(50);
    if limit == 0 || limit > MAX_USAGE_LOG_PAGE_SIZE {
        return Err(UsageLogsError::InvalidInput);
    }
    let binding = digest(&(&scope_key, &query.range, &query.filter, time_zone))?;
    let cursor: Option<Cursor> = query.cursor.as_ref().map(|value| {
        if value.len() > 4096 { return Err(UsageLogsError::InvalidInput); }
        serde_json::from_str(value).map_err(|_| UsageLogsError::InvalidInput)
    }).transpose()?;
    let resolved = resolve_usage_range(&query.range, time_zone, now)
        .map_err(|_| UsageLogsError::InvalidInput)?;
    let range = match &cursor {
        Some(cursor) if cursor.binding == binding => {
            let frozen = match cursor.range.start_unix_seconds {
                Some(start) => UsageRange::Absolute {
                    start_unix_seconds: start,
                    end_unix_seconds: cursor.range.end_unix_seconds,
                },
                None => UsageRange::All,
            };
            let checked = resolve_usage_range(
                &frozen, &cursor.range.time_zone, cursor.range.end_unix_seconds,
            ).map_err(|_| UsageLogsError::InvalidInput)?;
            if checked != cursor.range { return Err(UsageLogsError::InvalidInput); }
            cursor.range.clone()
        }
        Some(_) => return Err(UsageLogsError::InvalidInput),
        None => resolved,
    };
    let transaction = connection.unchecked_transaction().map_err(storage)?;
    // Match the usage_records_dedup_time expression index. The id breaks ties
    // in the same order as the cursor, including at page boundaries.
    let mut statement = transaction.prepare(
        "SELECT payload_json FROM usage_records
         WHERE scope_key=?1
           AND json_extract(payload_json, '$.record.started_at_unix_seconds') >= ?2
           AND json_extract(payload_json, '$.record.started_at_unix_seconds') < ?3
         ORDER BY json_extract(payload_json, '$.record.started_at_unix_seconds') DESC, record_id DESC"
    ).map_err(storage)?;
    let mut rows = statement.query(rusqlite::params![
        scope_key, range.start_unix_seconds.map_or(i64::MIN, |start| start.0),
        range.end_unix_seconds.0,
    ]).map_err(storage)?;
    let mut counts = empty_counts();
    let mut groups = BTreeMap::new();
    let mut status_codes = BTreeSet::new();
    let mut hasher = Sha256::new();
    let mut items = Vec::with_capacity(limit as usize);
    let mut current_page = 1;
    let mut has_more = false;
    while let Some(row) = rows.next().map_err(storage)? {
        let payload = row.get_ref(0).map_err(storage)?.as_str()
            .map_err(|_| UsageLogsError::StorageUnavailable)?;
        let value: StoredUsageRecord = serde_json::from_str(payload)
            .map_err(|_| UsageLogsError::StorageUnavailable)?;
        if !effective_usage_log_filter(&value.record, &query.filter, &range) {
            continue;
        }
        if let Some(code) = value.status_code.filter(|code| (100..=599).contains(code)) {
            status_codes.insert(code);
        }
        if query.filter.status_code.is_some_and(|code| value.status_code != Some(code)) {
            continue;
        }
        // Include the whole filtered snapshot, even rows before the cursor.
        hasher.update((payload.len() as u64).to_le_bytes());
        hasher.update(payload.as_bytes());
        count(&mut counts, &value.record);
        let mut seen = std::collections::HashSet::new();
        for source in value.record.sources.iter().filter(|v| source_matches(v, &query.filter)) {
            let kind = match source.kind { UsageSourceKind::Native => 0, UsageSourceKind::Relay => 1, UsageSourceKind::Shiju => 2 };
            if value.record.sources.len() > 1 && !seen.insert((kind, source.app.as_str())) {
                continue;
            }
            let group = groups.entry((source.app.clone(), kind)).or_insert_with(|| UsageSourceDistribution {
                app: source.app.clone(), kind: source.kind, counts: empty_counts(),
            });
            count(&mut group.counts, &value.record);
        }

        if cursor.as_ref().is_some_and(|cursor| {
            (value.record.started_at_unix_seconds.0, value.record.id.as_str())
                >= (cursor.after_time, cursor.after_id.as_str())
        }) {
            continue;
        }
        if items.len() == limit as usize {
            if current_page >= page.unwrap_or(1) {
                has_more = true;
                continue;
            }
            // Only discard a full page once the next row exists. This clamps
            // oversized page numbers to the last non-empty page.
            items.clear();
            current_page += 1;
        }
        items.push(detail(value));
    }
    drop(rows);
    drop(statement);
    let mut revision = 0u64;
    let mut statement = transaction.prepare(
        "SELECT scope_key, revision FROM usage_statistics_revisions"
    ).map_err(storage)?;
    let revisions = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, u64>(1)?)))
        .map_err(storage)?;
    for row in revisions {
        let (encoded, value) = row.map_err(storage)?;
        let (row_scope, row_host, _): (ProjectScope, String, String) = serde_json::from_str(&encoded)
            .map_err(|_| UsageLogsError::StorageUnavailable)?;
        if row_scope == *scope && row_host == host {
            revision = revision.checked_add(value).ok_or(UsageLogsError::StorageUnavailable)?;
        }
    }
    drop(statement);
    transaction.commit().map_err(storage)?;
    hasher.update(revision.to_le_bytes());
    let snapshot = hex::encode(hasher.finalize());
    if cursor.as_ref().is_some_and(|v| v.snapshot != snapshot) {
        return Err(UsageLogsError::RevisionConflict);
    }
    let next_cursor = if has_more {
        let last = items.last().ok_or(UsageLogsError::StorageUnavailable)?;
        Some(serde_json::to_string(&Cursor {
            binding, range: range.clone(), snapshot,
            after_time: last.record.started_at_unix_seconds.0, after_id: last.record.id.clone(),
        }).map_err(|_| UsageLogsError::StorageUnavailable)?)
    } else { None };
    Ok(UsageLogResult {
        page: UsagePage { items, next_cursor, resolved_range: range, revision },
        counts, sources: groups.into_values().collect(),
        status_codes: status_codes.into_iter().collect(),
    })
}

pub fn get_usage_log_detail(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    id: &str,
) -> Result<Option<UsageLogDetail>, UsageLogsError> {
    if id.trim().is_empty() || id.contains('\0') { return Err(UsageLogsError::InvalidInput); }
    let payload: Option<String> = connection.query_row(
        "SELECT payload_json FROM usage_records WHERE scope_key=?1 AND record_id=?2",
        rusqlite::params![key(scope, host)?, id], |row| row.get(0),
    ).optional().map_err(storage)?;
    payload.map(|payload| serde_json::from_str(&payload).map(detail)
        .map_err(|_| UsageLogsError::StorageUnavailable)).transpose()
}
