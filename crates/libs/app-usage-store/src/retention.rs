use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    str::FromStr,
};

use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params, params_from_iter};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use {vw_api_transport::id::ProjectScope, vw_api_usage::*};

use super::store::{StoredUsageRecord, UsageStoreError, source_kind_str, status_str};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageRollupDimensions {
    pub day_unix_seconds: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at_unix_seconds: Option<i64>,
    pub provider: UsageProvider,
    pub sources: Vec<UsageSourceRef>,
    pub models: UsageModels,
    pub status: UsageRequestStatus,
    pub billable: bool,
    pub cost_source: UsageCostSource,
    pub token_shape: Option<UsageTokens>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageDailyRollup {
    pub dimensions: UsageRollupDimensions,
    pub request_count: u64,
    pub tokens: Option<UsageTokens>,
    pub known_cost_usd: String,
    pub unknown_cost_requests: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageRetentionError {
    InvalidInput,
    Cancelled,
    StorageUnavailable,
}
impl std::fmt::Display for UsageRetentionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for UsageRetentionError {}
fn storage(_: rusqlite::Error) -> UsageRetentionError {
    UsageRetentionError::StorageUnavailable
}
fn corrupt() -> UsageRetentionError {
    UsageRetentionError::StorageUnavailable
}

pub(super) fn initialize_retention(connection: &Connection) -> Result<(), UsageStoreError> {
    connection
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS usage_daily_rollups (
            scope_key TEXT NOT NULL,
            dimensions_key TEXT NOT NULL,
            payload_json TEXT NOT NULL,
            day_unix_seconds INTEGER,
            PRIMARY KEY(scope_key, dimensions_key));
        CREATE TABLE IF NOT EXISTS usage_archived_records (
            scope_key TEXT NOT NULL, record_id TEXT NOT NULL,
            PRIMARY KEY(scope_key, record_id));
        CREATE TABLE IF NOT EXISTS usage_archived_identities (
            scope_key TEXT NOT NULL, identity_key TEXT NOT NULL, record_id TEXT NOT NULL,
            PRIMARY KEY(scope_key, identity_key));",
        )
        .map_err(|_| UsageStoreError::StorageUnavailable)?;

    let mut statement = connection
        .prepare("PRAGMA table_info(usage_daily_rollups)")
        .map_err(|_| UsageStoreError::StorageUnavailable)?;
    let existing: HashSet<String> = statement
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|_| UsageStoreError::StorageUnavailable)?
        .collect::<rusqlite::Result<HashSet<_>>>()
        .map_err(|_| UsageStoreError::StorageUnavailable)?;
    drop(statement);

    let mut added_day = false;
    if !existing.contains("day_unix_seconds") {
        connection
            .execute_batch("ALTER TABLE usage_daily_rollups ADD COLUMN day_unix_seconds INTEGER;")
            .map_err(|_| UsageStoreError::StorageUnavailable)?;
        added_day = true;
    }

    let needs_backfill = added_day
        || connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM usage_daily_rollups WHERE day_unix_seconds IS NULL LIMIT 1)",
                [],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|_| UsageStoreError::StorageUnavailable)?;
    if needs_backfill {
        connection
            .execute_batch(
                "UPDATE usage_daily_rollups
                 SET day_unix_seconds = CAST(json_extract(payload_json, '$.dimensions.day_unix_seconds') AS INTEGER)
                 WHERE day_unix_seconds IS NULL;",
            )
            .map_err(|_| UsageStoreError::StorageUnavailable)?;
    }

    connection
        .execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_usage_daily_rollups_scope_day
                 ON usage_daily_rollups(scope_key, day_unix_seconds);",
        )
        .map_err(|_| UsageStoreError::StorageUnavailable)
}

fn scope_key(scope: &ProjectScope, host: &str) -> Result<String, UsageRetentionError> {
    if host.trim().is_empty() || host.contains('\0') {
        return Err(UsageRetentionError::InvalidInput);
    }
    serde_json::to_string(&(scope, host)).map_err(|_| UsageRetentionError::InvalidInput)
}

pub fn load_daily_rollups(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
) -> Result<Vec<UsageDailyRollup>, UsageRetentionError> {
    let key = scope_key(scope, host)?;
    let mut statement = connection
        .prepare_cached(
            "SELECT payload_json FROM usage_daily_rollups WHERE scope_key=?1 ORDER BY dimensions_key",
        )
        .map_err(storage)?;
    let rows = statement.query_map([key], |row| row.get::<_, String>(0)).map_err(storage)?;
    rows.map(|row| serde_json::from_str(&row.map_err(storage)?).map_err(|_| corrupt())).collect()
}

pub(crate) fn load_daily_rollups_filtered(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    start_unix_seconds: Option<i64>,
    end_unix_seconds: i64,
    inclusive_end: bool,
    filter: &UsageFilter,
) -> Result<Vec<UsageDailyRollup>, UsageRetentionError> {
    let key = scope_key(scope, host)?;
    let mut sql = String::from("SELECT payload_json FROM usage_daily_rollups WHERE scope_key = ?");
    let mut values: Vec<SqlValue> = vec![SqlValue::Text(key)];

    if let Some(start) = start_unix_seconds {
        sql.push_str(" AND day_unix_seconds >= ?");
        values.push(SqlValue::Integer(start.saturating_sub(86_399)));
    }
    if inclusive_end {
        sql.push_str(" AND day_unix_seconds <= ?");
    } else {
        sql.push_str(" AND day_unix_seconds < ?");
    }
    values.push(SqlValue::Integer(end_unix_seconds));

    if let Some(provider) = &filter.provider {
        match provider {
            UsageProvider::Unknown => {
                sql.push_str(
                    " AND json_extract(payload_json, '$.dimensions.provider.kind') = 'unknown'",
                );
            }
            UsageProvider::Known { provider_id } => {
                sql.push_str(
                    " AND json_extract(payload_json, '$.dimensions.provider.kind') = 'known'
                      AND json_extract(payload_json, '$.dimensions.provider.provider_id') = ?",
                );
                values.push(SqlValue::Text(provider_id.clone()));
            }
        }
    }
    if let Some(status) = filter.status {
        sql.push_str(" AND json_extract(payload_json, '$.dimensions.status') = ?");
        values.push(SqlValue::Text(status_str(status).to_owned()));
    }
    if let Some(billable) = filter.billable {
        sql.push_str(" AND json_extract(payload_json, '$.dimensions.billable') = ?");
        values.push(SqlValue::Integer(i64::from(billable)));
    }
    if let Some(model) = &filter.request_model {
        sql.push_str(" AND json_extract(payload_json, '$.dimensions.models.request_model') = ?");
        values.push(SqlValue::Text(model.clone()));
    }
    if let Some(model) = &filter.response_model {
        sql.push_str(" AND json_extract(payload_json, '$.dimensions.models.response_model') = ?");
        values.push(SqlValue::Text(model.clone()));
    }
    if let Some(model) = &filter.pricing_model {
        sql.push_str(" AND json_extract(payload_json, '$.dimensions.models.pricing_model') = ?");
        values.push(SqlValue::Text(model.clone()));
    }
    if filter.app.is_some() || filter.source_kind.is_some() || filter.native_session_id.is_some() {
        sql.push_str(
            " AND EXISTS(SELECT 1 FROM json_each(payload_json, '$.dimensions.sources') AS s WHERE 1=1",
        );
        if let Some(app) = &filter.app {
            sql.push_str(" AND json_extract(s.value, '$.app') = ?");
            values.push(SqlValue::Text(app.clone()));
        }
        if let Some(kind) = filter.source_kind {
            sql.push_str(" AND json_extract(s.value, '$.kind') = ?");
            values.push(SqlValue::Text(source_kind_str(kind).to_owned()));
        }
        if let Some(session_id) = &filter.native_session_id {
            sql.push_str(" AND json_extract(s.value, '$.native_session_id') = ?");
            values.push(SqlValue::Text(session_id.clone()));
        }
        sql.push(')');
    }
    sql.push_str(" ORDER BY dimensions_key");

    let mut statement = connection.prepare_cached(&sql).map_err(storage)?;
    let rows = statement
        .query_map(params_from_iter(values.iter()), |row| row.get::<_, String>(0))
        .map_err(storage)?;
    rows.map(|row| serde_json::from_str(&row.map_err(storage)?).map_err(|_| corrupt())).collect()
}

struct RollupAccumulator {
    dimensions: UsageRollupDimensions,
    request_count: u64,
    tokens: Option<UsageTokens>,
    known_cost: Decimal,
    unknown_cost_requests: u64,
}

impl RollupAccumulator {
    fn from_rollup(rollup: UsageDailyRollup) -> Result<Self, UsageRetentionError> {
        let known_cost = Decimal::from_str(&rollup.known_cost_usd).map_err(|_| corrupt())?;
        if known_cost < Decimal::ZERO {
            return Err(corrupt());
        }
        Ok(Self {
            dimensions: rollup.dimensions,
            request_count: rollup.request_count,
            tokens: rollup.tokens,
            known_cost,
            unknown_cost_requests: rollup.unknown_cost_requests,
        })
    }

    fn empty(dimensions: UsageRollupDimensions, tokens: Option<UsageTokens>) -> Self {
        Self {
            dimensions,
            request_count: 0,
            tokens,
            known_cost: Decimal::ZERO,
            unknown_cost_requests: 0,
        }
    }

    fn merge_tokens(&mut self, incoming: Option<&UsageTokens>) -> Result<(), UsageRetentionError> {
        if let (Some(sum), Some(tokens)) = (&mut self.tokens, incoming) {
            for (sum, value) in [
                (&mut sum.input, tokens.input),
                (&mut sum.output, tokens.output),
                (&mut sum.reasoning, tokens.reasoning),
                (&mut sum.cache_read, tokens.cache_read),
                (&mut sum.cache_creation, tokens.cache_creation),
                (&mut sum.cache_creation_1h, tokens.cache_creation_1h),
            ] {
                if let (Some(a), Some(b)) = (*sum, value) {
                    *sum = Some(a.checked_add(b).ok_or_else(corrupt)?);
                }
            }
        }
        Ok(())
    }

    fn merge_rollup(&mut self, rollup: &UsageDailyRollup) -> Result<(), UsageRetentionError> {
        self.request_count =
            self.request_count.checked_add(rollup.request_count).ok_or_else(corrupt)?;
        self.unknown_cost_requests = self
            .unknown_cost_requests
            .checked_add(rollup.unknown_cost_requests)
            .ok_or_else(corrupt)?;
        let amount = Decimal::from_str(&rollup.known_cost_usd).map_err(|_| corrupt())?;
        if amount < Decimal::ZERO {
            return Err(corrupt());
        }
        self.known_cost = self.known_cost.checked_add(amount).ok_or_else(corrupt)?;
        self.merge_tokens(rollup.tokens.as_ref())
    }

    fn into_rollup(self) -> UsageDailyRollup {
        UsageDailyRollup {
            dimensions: self.dimensions,
            request_count: self.request_count,
            tokens: self.tokens,
            known_cost_usd: self.known_cost.normalize().to_string(),
            unknown_cost_requests: self.unknown_cost_requests,
        }
    }
}

fn load_or_create_group<'a>(
    tx: &rusqlite::Transaction<'_>,
    key: &str,
    groups: &'a mut BTreeMap<String, RollupAccumulator>,
    group_key: &str,
    dimensions: UsageRollupDimensions,
    token_shape: Option<UsageTokens>,
) -> Result<&'a mut RollupAccumulator, UsageRetentionError> {
    if !groups.contains_key(group_key) {
        let old: Option<String> = tx
            .prepare_cached(
                "SELECT payload_json FROM usage_daily_rollups WHERE scope_key=?1 AND dimensions_key=?2",
            )
            .and_then(|mut statement| {
                statement.query_row(params![key, group_key], |row| row.get(0)).optional()
            })
            .map_err(storage)?;
        let aggregate = match old {
            Some(payload) => {
                let mut rollup: UsageDailyRollup =
                    serde_json::from_str(&payload).map_err(|_| corrupt())?;
                rollup.dimensions.started_at_unix_seconds = None;
                RollupAccumulator::from_rollup(rollup)?
            }
            None => RollupAccumulator::empty(dimensions, token_shape),
        };
        groups.insert(group_key.to_owned(), aggregate);
    }
    groups.get_mut(group_key).ok_or_else(corrupt)
}

pub fn rollup_and_prune(
    connection: &mut Connection,
    scope: &ProjectScope,
    host: &str,
    now_unix_seconds: i64,
    cancelled: impl Fn() -> bool,
) -> Result<u64, UsageRetentionError> {
    let key = scope_key(scope, host)?;
    let cutoff = now_unix_seconds
        .div_euclid(86400)
        .checked_mul(86400)
        .and_then(|day| day.checked_sub(30 * 86400))
        .ok_or(UsageRetentionError::InvalidInput)?;
    let check_cancelled = || if cancelled() { Err(UsageRetentionError::Cancelled) } else { Ok(()) };
    check_cancelled()?;
    let tx =
        connection.transaction_with_behavior(TransactionBehavior::Immediate).map_err(storage)?;

    let mut groups: BTreeMap<String, RollupAccumulator> = BTreeMap::new();
    let mut legacy_keys = Vec::new();
    {
        let mut legacy_stmt = tx
            .prepare_cached(
                "SELECT dimensions_key, payload_json FROM usage_daily_rollups
                 WHERE scope_key=?1 AND dimensions_key LIKE '%\"started_at_unix_seconds\":%'",
            )
            .map_err(storage)?;
        let mut rows = legacy_stmt.query([&key]).map_err(storage)?;
        while let Some(row) = rows.next().map_err(storage)? {
            check_cancelled()?;
            let old_key: String = row.get(0).map_err(storage)?;
            let payload: String = row.get(1).map_err(storage)?;
            let mut rollup: UsageDailyRollup =
                serde_json::from_str(&payload).map_err(|_| corrupt())?;
            if rollup.dimensions.started_at_unix_seconds.is_none() {
                continue;
            }
            rollup.dimensions.started_at_unix_seconds = None;
            let canonical_key = serde_json::to_string(&rollup.dimensions).map_err(|_| corrupt())?;
            let token_shape = rollup.dimensions.token_shape.clone();
            let dimensions = rollup.dimensions.clone();
            let aggregate = load_or_create_group(
                &tx,
                &key,
                &mut groups,
                &canonical_key,
                dimensions,
                token_shape,
            )?;
            aggregate.merge_rollup(&rollup)?;
            legacy_keys.push(old_key);
        }
    }

    let mut ids = Vec::new();
    let mut affected_apps = BTreeSet::new();
    {
        let mut statement = tx
            .prepare_cached(
                "SELECT record_id, payload_json FROM usage_records
                 WHERE scope_key=?1 AND started_at < ?2",
            )
            .map_err(storage)?;
        let mut rows = statement.query(params![&key, cutoff]).map_err(storage)?;
        while let Some(row) = rows.next().map_err(storage)? {
            check_cancelled()?;
            let id: String = row.get(0).map_err(storage)?;
            let payload: String = row.get(1).map_err(storage)?;
            let stored: StoredUsageRecord =
                serde_json::from_str(&payload).map_err(|_| corrupt())?;
            let record = stored.record;
            if record.started_at_unix_seconds.0 >= cutoff {
                continue;
            }
            if record.id != id {
                return Err(corrupt());
            }
            let mut sources = record.sources.clone();
            for source in &mut sources {
                affected_apps.insert(source.app.clone());
                source.source_id.clear();
                source.native_request_id = None;
            }
            let mut shape = record.tokens.clone();
            if let Some(tokens) = &mut shape {
                for count in [
                    &mut tokens.input,
                    &mut tokens.output,
                    &mut tokens.reasoning,
                    &mut tokens.cache_read,
                    &mut tokens.cache_creation,
                    &mut tokens.cache_creation_1h,
                ] {
                    if count.is_some() {
                        *count = Some(0);
                    }
                }
            }
            let dimensions = UsageRollupDimensions {
                started_at_unix_seconds: None,
                day_unix_seconds: record
                    .started_at_unix_seconds
                    .0
                    .div_euclid(86400)
                    .checked_mul(86400)
                    .ok_or_else(corrupt)?,
                provider: record.provider.clone(),
                sources,
                models: record.models.clone(),
                status: record.status,
                billable: record.billable,
                cost_source: record.cost.source,
                token_shape: shape.clone(),
            };
            let group_key = serde_json::to_string(&dimensions).map_err(|_| corrupt())?;
            let aggregate =
                load_or_create_group(&tx, &key, &mut groups, &group_key, dimensions, shape)?;
            aggregate.request_count = aggregate.request_count.checked_add(1).ok_or_else(corrupt)?;
            aggregate.merge_tokens(record.tokens.as_ref())?;
            match (&record.cost.source, &record.cost.amount_usd) {
                (UsageCostSource::Unknown, None) => {
                    aggregate.unknown_cost_requests =
                        aggregate.unknown_cost_requests.checked_add(1).ok_or_else(corrupt)?;
                }
                (UsageCostSource::Unknown, Some(_)) | (_, None) => return Err(corrupt()),
                (_, Some(amount)) => {
                    let amount = Decimal::from_str(amount).map_err(|_| corrupt())?;
                    if amount < Decimal::ZERO {
                        return Err(corrupt());
                    }
                    aggregate.known_cost =
                        aggregate.known_cost.checked_add(amount).ok_or_else(corrupt)?;
                }
            }
            ids.push(id);
        }
    }

    if legacy_keys.is_empty() && ids.is_empty() {
        drop(tx);
        return Ok(0);
    }

    {
        let mut delete_legacy = tx
            .prepare_cached(
                "DELETE FROM usage_daily_rollups WHERE scope_key=?1 AND dimensions_key=?2",
            )
            .map_err(storage)?;
        for old_key in &legacy_keys {
            check_cancelled()?;
            delete_legacy.execute(params![&key, old_key]).map_err(storage)?;
        }
    }

    {
        let mut upsert_rollup = tx
            .prepare_cached(
                "INSERT INTO usage_daily_rollups(scope_key, dimensions_key, payload_json, day_unix_seconds)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(scope_key, dimensions_key) DO UPDATE
                 SET payload_json=excluded.payload_json, day_unix_seconds=excluded.day_unix_seconds",
            )
            .map_err(storage)?;
        for (dimensions_key, aggregate) in groups {
            check_cancelled()?;
            let day = aggregate.dimensions.day_unix_seconds;
            let rollup = aggregate.into_rollup();
            let encoded = serde_json::to_string(&rollup).map_err(|_| corrupt())?;
            upsert_rollup
                .execute(params![&key, &dimensions_key, &encoded, day])
                .map_err(storage)?;
        }
    }

    {
        let mut insert_archived_record = tx
            .prepare_cached("INSERT INTO usage_archived_records VALUES (?1,?2)")
            .map_err(storage)?;
        let mut insert_archived_identities = tx
            .prepare_cached(
                "INSERT INTO usage_archived_identities SELECT scope_key,identity_key,record_id
                 FROM usage_source_identities WHERE scope_key=?1 AND record_id=?2",
            )
            .map_err(storage)?;
        let mut delete_identities = tx
            .prepare_cached(
                "DELETE FROM usage_source_identities WHERE scope_key=?1 AND record_id=?2",
            )
            .map_err(storage)?;
        let mut delete_record = tx
            .prepare_cached("DELETE FROM usage_records WHERE scope_key=?1 AND record_id=?2")
            .map_err(storage)?;
        for id in &ids {
            check_cancelled()?;
            insert_archived_record.execute(params![&key, id]).map_err(storage)?;
            insert_archived_identities.execute(params![&key, id]).map_err(storage)?;
            delete_identities.execute(params![&key, id]).map_err(storage)?;
            delete_record.execute(params![&key, id]).map_err(storage)?;
        }
    }

    for app in &affected_apps {
        super::source_settings::advance_statistics_revision(&tx, scope, host, app)
            .map_err(|_| corrupt())?;
    }
    check_cancelled()?;
    tx.commit().map_err(storage)?;
    if !affected_apps.is_empty() {
        super::source_settings::notify_statistics_revision_changed();
    }
    Ok(ids.len() as u64)
}
