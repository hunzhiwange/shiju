use std::collections::BTreeMap;

use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OptionalExtension, params_from_iter};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use {vw_api_transport::id::ProjectScope, vw_api_usage::*};

use super::{
    ranges::resolve_usage_range,
    source_settings::load_scope_revisions,
    store::{StoredUsageRecord, append_usage_record_filter_sql, source_kind_str},
};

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
        && filter
            .request_model
            .as_ref()
            .is_none_or(|v| Some(v) == record.models.request_model.as_ref())
        && filter
            .response_model
            .as_ref()
            .is_none_or(|v| Some(v) == record.models.response_model.as_ref())
        && filter
            .pricing_model
            .as_ref()
            .is_none_or(|v| Some(v) == record.models.pricing_model.as_ref())
        && filter.status.is_none_or(|v| v == record.status)
        && filter.billable.is_none_or(|v| v == record.billable)
        && (filter.app.is_none()
            && filter.source_kind.is_none()
            && filter.native_session_id.is_none()
            || record.sources.iter().any(|source| source_matches(source, filter)))
}
fn source_matches(source: &UsageSourceRef, filter: &UsageFilter) -> bool {
    filter.app.as_ref().is_none_or(|v| v == &source.app)
        && filter.source_kind.is_none_or(|v| v == source.kind)
        && filter
            .native_session_id
            .as_ref()
            .is_none_or(|v| Some(v) == source.native_session_id.as_ref())
}
fn detail(value: StoredUsageRecord) -> UsageLogDetail {
    let error_message = value.failure.map(|failure| failure.message().to_owned());
    UsageLogDetail { record: value.record, status_code: value.status_code, error_message }
}
fn parse_source_kind(raw: &str) -> Result<(UsageSourceKind, u8), UsageLogsError> {
    match raw {
        "native" => Ok((UsageSourceKind::Native, 0)),
        "relay" => Ok((UsageSourceKind::Relay, 1)),
        "shiju" => Ok((UsageSourceKind::Shiju, 2)),
        _ => Err(UsageLogsError::StorageUnavailable),
    }
}

fn query_counts_sql(
    connection: &Connection,
    scope_key: &str,
    range: &UsageResolvedRange,
    filter: &UsageFilter,
) -> Result<UsageRequestCounts, UsageLogsError> {
    let mut sql = String::from(
        "SELECT COUNT(*),
                COALESCE(SUM(billable), 0),
                COALESCE(SUM(CASE WHEN cost_source = 'unknown' THEN 1 ELSE 0 END), 0)
         FROM usage_records
         WHERE scope_key = ?",
    );
    let mut params = vec![SqlValue::Text(scope_key.to_owned())];
    append_usage_record_filter_sql(
        &mut sql,
        &mut params,
        None,
        range.start_unix_seconds.map(|start| start.0),
        Some((range.end_unix_seconds.0, false)),
        filter,
        true,
    );
    let mut statement = connection.prepare_cached(&sql).map_err(storage)?;
    statement
        .query_row(params_from_iter(params.iter()), |row| {
            Ok(UsageRequestCounts {
                total_requests: row.get::<_, i64>(0)? as u64,
                billable_requests: row.get::<_, i64>(1)? as u64,
                unknown_cost_requests: row.get::<_, i64>(2)? as u64,
            })
        })
        .map_err(storage)
}

fn query_status_codes_sql(
    connection: &Connection,
    scope_key: &str,
    range: &UsageResolvedRange,
    filter: &UsageFilter,
) -> Result<Vec<u16>, UsageLogsError> {
    let mut sql = String::from(
        "SELECT DISTINCT CAST(json_extract(payload_json, '$.status_code') AS INTEGER) AS code
         FROM usage_records
         WHERE scope_key = ?",
    );
    let mut params = vec![SqlValue::Text(scope_key.to_owned())];
    append_usage_record_filter_sql(
        &mut sql,
        &mut params,
        None,
        range.start_unix_seconds.map(|start| start.0),
        Some((range.end_unix_seconds.0, false)),
        filter,
        false,
    );
    sql.push_str(
        " AND json_extract(payload_json, '$.status_code') BETWEEN 100 AND 599
          ORDER BY code ASC",
    );
    let mut statement = connection.prepare_cached(&sql).map_err(storage)?;
    let mut rows = statement.query(params_from_iter(params.iter())).map_err(storage)?;
    let mut codes = Vec::new();
    while let Some(row) = rows.next().map_err(storage)? {
        let code: i64 = row.get(0).map_err(storage)?;
        if let Ok(code) = u16::try_from(code) {
            codes.push(code);
        }
    }
    Ok(codes)
}

fn query_sources_sql(
    connection: &Connection,
    scope_key: &str,
    range: &UsageResolvedRange,
    filter: &UsageFilter,
) -> Result<Vec<UsageSourceDistribution>, UsageLogsError> {
    let mut sql = String::from(
        "SELECT src_app, src_kind,
                COUNT(*),
                COALESCE(SUM(billable), 0),
                COALESCE(SUM(CASE WHEN cost_source = 'unknown' THEN 1 ELSE 0 END), 0)
         FROM (
             SELECT DISTINCT r.record_id,
                    json_extract(s.value, '$.app') AS src_app,
                    json_extract(s.value, '$.kind') AS src_kind,
                    r.billable,
                    r.cost_source
             FROM usage_records r, json_each(r.payload_json, '$.record.sources') AS s
             WHERE r.scope_key = ?",
    );
    let mut params = vec![SqlValue::Text(scope_key.to_owned())];
    append_usage_record_filter_sql(
        &mut sql,
        &mut params,
        Some("r"),
        range.start_unix_seconds.map(|start| start.0),
        Some((range.end_unix_seconds.0, false)),
        filter,
        true,
    );
    if let Some(app) = &filter.app {
        sql.push_str(" AND json_extract(s.value, '$.app') = ?");
        params.push(SqlValue::Text(app.clone()));
    }
    if let Some(kind) = filter.source_kind {
        sql.push_str(" AND json_extract(s.value, '$.kind') = ?");
        params.push(SqlValue::Text(source_kind_str(kind).to_owned()));
    }
    if let Some(session_id) = &filter.native_session_id {
        sql.push_str(" AND json_extract(s.value, '$.native_session_id') = ?");
        params.push(SqlValue::Text(session_id.clone()));
    }
    sql.push_str(") GROUP BY src_app, src_kind");

    let mut statement = connection.prepare_cached(&sql).map_err(storage)?;
    let mut rows = statement.query(params_from_iter(params.iter())).map_err(storage)?;
    let mut groups = BTreeMap::new();
    while let Some(row) = rows.next().map_err(storage)? {
        let app: String = row.get(0).map_err(storage)?;
        let kind_raw: String = row.get(1).map_err(storage)?;
        let (kind, order) = parse_source_kind(&kind_raw)?;
        let counts = UsageRequestCounts {
            total_requests: row.get::<_, i64>(2).map_err(storage)? as u64,
            billable_requests: row.get::<_, i64>(3).map_err(storage)? as u64,
            unknown_cost_requests: row.get::<_, i64>(4).map_err(storage)? as u64,
        };
        groups.insert((app.clone(), order), UsageSourceDistribution { app, kind, counts });
    }
    Ok(groups.into_values().collect())
}

pub fn query_usage_sources(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    range: &UsageResolvedRange,
    filter: &UsageFilter,
) -> Result<Vec<UsageSourceDistribution>, UsageLogsError> {
    let scope_key = key(scope, host)?;
    query_sources_sql(connection, &scope_key, range, filter)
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
    let cursor: Option<Cursor> = query
        .cursor
        .as_ref()
        .map(|value| {
            if value.len() > 4096 {
                return Err(UsageLogsError::InvalidInput);
            }
            serde_json::from_str(value).map_err(|_| UsageLogsError::InvalidInput)
        })
        .transpose()?;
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
                &frozen,
                &cursor.range.time_zone,
                cursor.range.end_unix_seconds,
            )
            .map_err(|_| UsageLogsError::InvalidInput)?;
            if checked != cursor.range {
                return Err(UsageLogsError::InvalidInput);
            }
            cursor.range.clone()
        }
        Some(_) => return Err(UsageLogsError::InvalidInput),
        None => resolved,
    };

    let transaction = connection.unchecked_transaction().map_err(storage)?;
    let counts = query_counts_sql(&transaction, &scope_key, &range, &query.filter)?;
    let status_codes = query_status_codes_sql(&transaction, &scope_key, &range, &query.filter)?;
    let sources = query_sources_sql(&transaction, &scope_key, &range, &query.filter)?;
    let scope_revisions = load_scope_revisions(&transaction, scope, host)
        .map_err(|_| UsageLogsError::StorageUnavailable)?;
    let mut revision = 0u64;
    for value in scope_revisions.values() {
        revision = revision.checked_add(*value).ok_or(UsageLogsError::StorageUnavailable)?;
    }

    let snapshot = digest(&(&scope_revisions, &counts, &status_codes, &sources))?;
    if cursor.as_ref().is_some_and(|v| v.snapshot != snapshot) {
        return Err(UsageLogsError::RevisionConflict);
    }

    let mut items = Vec::with_capacity(limit as usize);
    let mut has_more = false;
    if counts.total_requests > 0 {
        let mut sql = String::from("SELECT payload_json FROM usage_records WHERE scope_key = ?");
        let mut params = vec![SqlValue::Text(scope_key.clone())];
        append_usage_record_filter_sql(
            &mut sql,
            &mut params,
            None,
            range.start_unix_seconds.map(|start| start.0),
            Some((range.end_unix_seconds.0, false)),
            &query.filter,
            true,
        );
        let fetch_limit = i64::from(limit) + 1;
        if let Some(cursor) = &cursor {
            sql.push_str(
                " AND (started_at < ? OR (started_at = ? AND record_id < ?))
                  ORDER BY started_at DESC, record_id DESC
                  LIMIT ?",
            );
            params.push(SqlValue::Integer(cursor.after_time));
            params.push(SqlValue::Integer(cursor.after_time));
            params.push(SqlValue::Text(cursor.after_id.clone()));
            params.push(SqlValue::Integer(fetch_limit));
        } else {
            let offset = page.map_or(0u64, |p| {
                let limit_u64 = u64::from(limit);
                let last_page = counts.total_requests.div_ceil(limit_u64).max(1);
                (p.min(last_page) - 1) * limit_u64
            });
            sql.push_str(" ORDER BY started_at DESC, record_id DESC LIMIT ?");
            params.push(SqlValue::Integer(fetch_limit));
            if offset > 0 {
                sql.push_str(" OFFSET ?");
                params.push(SqlValue::Integer(
                    i64::try_from(offset).map_err(|_| UsageLogsError::StorageUnavailable)?,
                ));
            }
        }
        let mut statement = transaction.prepare_cached(&sql).map_err(storage)?;
        let mut rows = statement.query(params_from_iter(params.iter())).map_err(storage)?;
        while let Some(row) = rows.next().map_err(storage)? {
            if items.len() == limit as usize {
                has_more = true;
                break;
            }
            let payload = row
                .get_ref(0)
                .map_err(storage)?
                .as_str()
                .map_err(|_| UsageLogsError::StorageUnavailable)?;
            let value: StoredUsageRecord =
                serde_json::from_str(payload).map_err(|_| UsageLogsError::StorageUnavailable)?;
            items.push(detail(value));
        }
    }
    transaction.commit().map_err(storage)?;

    let next_cursor = if has_more {
        let last = items.last().ok_or(UsageLogsError::StorageUnavailable)?;
        Some(
            serde_json::to_string(&Cursor {
                binding,
                range: range.clone(),
                snapshot,
                after_time: last.record.started_at_unix_seconds.0,
                after_id: last.record.id.clone(),
            })
            .map_err(|_| UsageLogsError::StorageUnavailable)?,
        )
    } else {
        None
    };
    Ok(UsageLogResult {
        page: UsagePage { items, next_cursor, resolved_range: range, revision },
        counts,
        sources,
        status_codes,
    })
}

pub fn get_usage_log_detail(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    id: &str,
) -> Result<Option<UsageLogDetail>, UsageLogsError> {
    if id.trim().is_empty() || id.contains('\0') {
        return Err(UsageLogsError::InvalidInput);
    }
    let scope_key = key(scope, host)?;
    let payload: Option<String> = connection
        .prepare_cached(
            "SELECT payload_json FROM usage_records WHERE scope_key=?1 AND record_id=?2",
        )
        .and_then(|mut statement| {
            statement.query_row(rusqlite::params![scope_key, id], |row| row.get(0)).optional()
        })
        .map_err(storage)?;
    payload
        .map(|payload| {
            serde_json::from_str(&payload)
                .map(detail)
                .map_err(|_| UsageLogsError::StorageUnavailable)
        })
        .transpose()
}
