use std::collections::HashSet;

use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use {
    vw_api_transport::id::ProjectScope,
    vw_api_usage::{
        UsageCostSource, UsageFilter, UsageProvider, UsageRecord, UsageRequestStatus,
        UsageSourceKind,
    },
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageSourceIdentity {
    pub target_host: String,
    pub app: String,
    pub instance_id: String,
    pub kind: UsageSourceKind,
    pub file_identity: String,
    pub native_session_id: Option<String>,
    pub native_request_id: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageFailure {
    Upstream,
    Timeout,
    Cancelled,
    PermissionDenied,
}

impl UsageFailure {
    pub fn message(self) -> &'static str {
        match self {
            Self::Upstream => "Upstream request failed",
            Self::Timeout => "Request timed out",
            Self::Cancelled => "Request cancelled",
            Self::PermissionDenied => "Request permission denied",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredUsageRecord {
    pub record: UsageRecord,
    pub status_code: Option<u16>,
    pub failure: Option<UsageFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageSaveOutcome {
    Inserted { record_id: String },
    Replayed { record_id: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageStoreError {
    InvalidInput,
    IdentityConflict,
    StorageUnavailable,
}

impl std::fmt::Display for UsageStoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for UsageStoreError {}

fn storage_error(_: rusqlite::Error) -> UsageStoreError {
    UsageStoreError::StorageUnavailable
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterializedRecordColumns<'a> {
    pub started_at: i64,
    pub provider_id: Option<&'a str>,
    pub app: Option<&'a str>,
    pub model: Option<&'a str>,
    pub status: &'static str,
    pub billable: i64,
    pub cost_source: &'static str,
}

pub fn status_str(status: UsageRequestStatus) -> &'static str {
    match status {
        UsageRequestStatus::Succeeded => "succeeded",
        UsageRequestStatus::Failed => "failed",
        UsageRequestStatus::Cancelled => "cancelled",
        UsageRequestStatus::Unknown => "unknown",
    }
}

pub fn cost_source_str(source: UsageCostSource) -> &'static str {
    match source {
        UsageCostSource::Unknown => "unknown",
        UsageCostSource::Native => "native",
        UsageCostSource::Calculated => "calculated",
        UsageCostSource::Estimated => "estimated",
    }
}

pub fn source_kind_str(kind: UsageSourceKind) -> &'static str {
    match kind {
        UsageSourceKind::Native => "native",
        UsageSourceKind::Relay => "relay",
        UsageSourceKind::Shiju => "shiju",
    }
}

pub fn materialize_record_columns(record: &UsageRecord) -> MaterializedRecordColumns<'_> {
    let provider_id = match &record.provider {
        UsageProvider::Unknown => None,
        UsageProvider::Known { provider_id } => Some(provider_id.as_str()),
    };
    let app = record.sources.first().and_then(|first| {
        record.sources.iter().all(|source| source.app == first.app).then_some(first.app.as_str())
    });
    let model = [
        record.models.pricing_model.as_deref(),
        record.models.response_model.as_deref(),
        record.models.request_model.as_deref(),
    ]
    .into_iter()
    .flatten()
    .find(|value| !value.is_empty());
    MaterializedRecordColumns {
        started_at: record.started_at_unix_seconds.0,
        provider_id,
        app,
        model,
        status: status_str(record.status),
        billable: i64::from(record.billable),
        cost_source: cost_source_str(record.cost.source),
    }
}

pub fn update_usage_record_payload(
    connection: &Connection,
    scope_key: &str,
    record_id: &str,
    value: &StoredUsageRecord,
    payload: &str,
) -> Result<usize, UsageStoreError> {
    let cols = materialize_record_columns(&value.record);
    let mut statement = connection
        .prepare_cached(
            "UPDATE usage_records
             SET payload_json=?3, started_at=?4, provider_id=?5, app=?6,
                 model=?7, status=?8, billable=?9, cost_source=?10
             WHERE scope_key=?1 AND record_id=?2",
        )
        .map_err(storage_error)?;
    statement
        .execute(params![
            scope_key,
            record_id,
            payload,
            cols.started_at,
            cols.provider_id,
            cols.app,
            cols.model,
            cols.status,
            cols.billable,
            cols.cost_source,
        ])
        .map_err(storage_error)
}

pub fn update_usage_record_payload_and_error(
    connection: &Connection,
    scope_key: &str,
    record_id: &str,
    value: &StoredUsageRecord,
    payload: &str,
    error_message: Option<&str>,
) -> Result<usize, UsageStoreError> {
    let cols = materialize_record_columns(&value.record);
    let mut statement = connection
        .prepare_cached(
            "UPDATE usage_records
             SET payload_json=?3, error_message=?4, started_at=?5, provider_id=?6,
                 app=?7, model=?8, status=?9, billable=?10, cost_source=?11
             WHERE scope_key=?1 AND record_id=?2",
        )
        .map_err(storage_error)?;
    statement
        .execute(params![
            scope_key,
            record_id,
            payload,
            error_message,
            cols.started_at,
            cols.provider_id,
            cols.app,
            cols.model,
            cols.status,
            cols.billable,
            cols.cost_source,
        ])
        .map_err(storage_error)
}

pub fn append_usage_record_filter_sql(
    sql: &mut String,
    params: &mut Vec<SqlValue>,
    table_alias: Option<&str>,
    start_unix_seconds: Option<i64>,
    end_unix_seconds: Option<(i64, bool)>,
    filter: &UsageFilter,
    include_status_code: bool,
) {
    let col = |name: &str| match table_alias {
        Some(alias) => format!("{alias}.{name}"),
        None => name.to_owned(),
    };
    if let Some(start) = start_unix_seconds {
        sql.push_str(&format!(" AND {} >= ?", col("started_at")));
        params.push(SqlValue::Integer(start));
    }
    if let Some((end, inclusive)) = end_unix_seconds {
        let op = if inclusive { "<=" } else { "<" };
        sql.push_str(&format!(" AND {} {op} ?", col("started_at")));
        params.push(SqlValue::Integer(end));
    }
    if let Some(provider) = &filter.provider {
        match provider {
            UsageProvider::Unknown => {
                sql.push_str(&format!(" AND {} IS NULL", col("provider_id")));
            }
            UsageProvider::Known { provider_id } => {
                sql.push_str(&format!(" AND {} = ?", col("provider_id")));
                params.push(SqlValue::Text(provider_id.clone()));
            }
        }
    }
    if let Some(status) = filter.status {
        sql.push_str(&format!(" AND {} = ?", col("status")));
        params.push(SqlValue::Text(status_str(status).to_owned()));
    }
    if let Some(billable) = filter.billable {
        sql.push_str(&format!(" AND {} = ?", col("billable")));
        params.push(SqlValue::Integer(i64::from(billable)));
    }
    let payload_col = col("payload_json");
    if let Some(model) = &filter.request_model {
        sql.push_str(&format!(
            " AND json_extract({payload_col}, '$.record.models.request_model') = ?"
        ));
        params.push(SqlValue::Text(model.clone()));
    }
    if let Some(model) = &filter.response_model {
        sql.push_str(&format!(
            " AND json_extract({payload_col}, '$.record.models.response_model') = ?"
        ));
        params.push(SqlValue::Text(model.clone()));
    }
    if let Some(model) = &filter.pricing_model {
        sql.push_str(&format!(
            " AND json_extract({payload_col}, '$.record.models.pricing_model') = ?"
        ));
        params.push(SqlValue::Text(model.clone()));
    }
    if include_status_code && let Some(code) = filter.status_code {
        sql.push_str(&format!(" AND json_extract({payload_col}, '$.status_code') = ?"));
        params.push(SqlValue::Integer(i64::from(code)));
    }
    let app_col = col("app");
    match (&filter.app, filter.source_kind, &filter.native_session_id) {
        (None, None, None) => {}
        (Some(app), None, None) => {
            sql.push_str(&format!(
                " AND ({app_col} = ? OR ({app_col} IS NULL AND EXISTS(SELECT 1 FROM json_each({payload_col}, '$.record.sources') AS s WHERE json_extract(s.value, '$.app') = ?)))"
            ));
            params.push(SqlValue::Text(app.clone()));
            params.push(SqlValue::Text(app.clone()));
        }
        (app, kind, session_id) => {
            if let Some(app) = app {
                sql.push_str(&format!(" AND ({app_col} = ? OR {app_col} IS NULL)"));
                params.push(SqlValue::Text(app.clone()));
            }
            sql.push_str(&format!(
                " AND EXISTS(SELECT 1 FROM json_each({payload_col}, '$.record.sources') AS s WHERE 1=1"
            ));
            if let Some(app) = app {
                sql.push_str(" AND json_extract(s.value, '$.app') = ?");
                params.push(SqlValue::Text(app.clone()));
            }
            if let Some(kind) = kind {
                sql.push_str(" AND json_extract(s.value, '$.kind') = ?");
                params.push(SqlValue::Text(source_kind_str(kind).to_owned()));
            }
            if let Some(session_id) = session_id {
                sql.push_str(" AND json_extract(s.value, '$.native_session_id') = ?");
                params.push(SqlValue::Text(session_id.clone()));
            }
            sql.push(')');
        }
    }
}

struct ImmediateTransactionGuard<'a> {
    connection: &'a Connection,
    committed: bool,
}

impl<'a> ImmediateTransactionGuard<'a> {
    fn begin(connection: &'a Connection) -> rusqlite::Result<Self> {
        connection.execute_batch("BEGIN IMMEDIATE;")?;
        Ok(Self { connection, committed: false })
    }

    fn commit(mut self) -> rusqlite::Result<()> {
        self.connection.execute_batch("COMMIT;")?;
        self.committed = true;
        Ok(())
    }
}

impl Drop for ImmediateTransactionGuard<'_> {
    fn drop(&mut self) {
        if !self.committed {
            let _ = self.connection.execute_batch("ROLLBACK;");
        }
    }
}

fn ensure_usage_record_columns(connection: &Connection) -> Result<(), UsageStoreError> {
    let mut statement =
        connection.prepare("PRAGMA table_info(usage_records)").map_err(storage_error)?;
    let existing: HashSet<String> = statement
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(storage_error)?
        .collect::<rusqlite::Result<HashSet<_>>>()
        .map_err(storage_error)?;
    drop(statement);

    let mut added_column = false;
    for (name, ddl) in [
        ("started_at", "ALTER TABLE usage_records ADD COLUMN started_at INTEGER"),
        ("provider_id", "ALTER TABLE usage_records ADD COLUMN provider_id TEXT"),
        ("app", "ALTER TABLE usage_records ADD COLUMN app TEXT"),
        ("model", "ALTER TABLE usage_records ADD COLUMN model TEXT"),
        ("status", "ALTER TABLE usage_records ADD COLUMN status TEXT"),
        ("billable", "ALTER TABLE usage_records ADD COLUMN billable INTEGER"),
        ("cost_source", "ALTER TABLE usage_records ADD COLUMN cost_source TEXT"),
    ] {
        if !existing.contains(name) {
            connection.execute_batch(ddl).map_err(storage_error)?;
            added_column = true;
        }
    }

    let needs_backfill = added_column
        || connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM usage_records WHERE started_at IS NULL LIMIT 1)",
                [],
                |row| row.get::<_, bool>(0),
            )
            .map_err(storage_error)?;
    if needs_backfill {
        connection
            .execute_batch(
                "UPDATE usage_records
                 SET
                     started_at = CAST(json_extract(payload_json, '$.record.started_at_unix_seconds') AS INTEGER),
                     provider_id = CASE
                         WHEN json_extract(payload_json, '$.record.provider.kind') = 'known'
                         THEN json_extract(payload_json, '$.record.provider.provider_id')
                         ELSE NULL
                     END,
                     app = CASE
                         WHEN (SELECT COUNT(DISTINCT json_extract(value, '$.app'))
                               FROM json_each(payload_json, '$.record.sources')) = 1
                         THEN json_extract(payload_json, '$.record.sources[0].app')
                         ELSE NULL
                     END,
                     model = COALESCE(
                         NULLIF(json_extract(payload_json, '$.record.models.pricing_model'), ''),
                         NULLIF(json_extract(payload_json, '$.record.models.response_model'), ''),
                         NULLIF(json_extract(payload_json, '$.record.models.request_model'), '')
                     ),
                     status = json_extract(payload_json, '$.record.status'),
                     billable = CASE WHEN json_extract(payload_json, '$.record.billable') THEN 1 ELSE 0 END,
                     cost_source = json_extract(payload_json, '$.record.cost.source')
                 WHERE started_at IS NULL;",
            )
            .map_err(storage_error)?;
    }

    connection
        .execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_usage_records_scope_time_id
                 ON usage_records(scope_key, started_at DESC, record_id DESC);
             CREATE INDEX IF NOT EXISTS idx_usage_records_scope_cost_source
                 ON usage_records(scope_key, cost_source, record_id);",
        )
        .map_err(storage_error)
}

pub fn initialize_usage_store_schema(connection: &Connection) -> Result<(), UsageStoreError> {
    let tx = ImmediateTransactionGuard::begin(connection).map_err(storage_error)?;
    connection
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS usage_records (
            scope_key TEXT NOT NULL,
            record_id TEXT NOT NULL,
            payload_json TEXT NOT NULL,
            error_message TEXT,
            started_at INTEGER,
            provider_id TEXT,
            app TEXT,
            model TEXT,
            status TEXT,
            billable INTEGER,
            cost_source TEXT,
            PRIMARY KEY (scope_key, record_id)
        );
        CREATE TABLE IF NOT EXISTS usage_source_identities (
            scope_key TEXT NOT NULL,
            identity_key TEXT NOT NULL,
            record_id TEXT NOT NULL,
            PRIMARY KEY (scope_key, identity_key),
            FOREIGN KEY (scope_key, record_id) REFERENCES usage_records(scope_key, record_id)
        );",
        )
        .map_err(storage_error)?;
    ensure_usage_record_columns(connection)?;
    super::retention::initialize_retention(connection)?;
    super::dedup::initialize(connection)?;
    super::exchange_store::initialize_exchange_store(connection)
        .map_err(|_| UsageStoreError::StorageUnavailable)?;
    super::source_settings::initialize_source_settings(connection)
        .map_err(|_| UsageStoreError::StorageUnavailable)?;
    super::pricing::initialize_pricing_store(connection)
        .map_err(|_| UsageStoreError::StorageUnavailable)?;
    super::cursors::initialize_usage_cursors(connection)
        .map_err(|_| UsageStoreError::StorageUnavailable)?;
    tx.commit().map_err(storage_error)
}

pub fn initialize_usage_store(connection: &mut Connection) -> Result<(), UsageStoreError> {
    initialize_usage_store_schema(connection)
}

pub fn save_usage_record(
    connection: &mut Connection,
    scope: &ProjectScope,
    identity: &UsageSourceIdentity,
    value: &StoredUsageRecord,
) -> Result<UsageSaveOutcome, UsageStoreError> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(storage_error)?;
    let (outcome, advanced) =
        save_usage_record_in_transaction_tracked(&transaction, scope, identity, value)?;
    transaction.commit().map_err(storage_error)?;
    if advanced {
        super::source_settings::notify_statistics_revision_changed();
    }
    Ok(outcome)
}

pub fn save_usage_record_in_transaction(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    identity: &UsageSourceIdentity,
    value: &StoredUsageRecord,
) -> Result<UsageSaveOutcome, UsageStoreError> {
    save_usage_record_in_transaction_tracked(transaction, scope, identity, value)
        .map(|(outcome, _)| outcome)
}

pub(crate) fn save_usage_record_in_transaction_tracked(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    identity: &UsageSourceIdentity,
    value: &StoredUsageRecord,
) -> Result<(UsageSaveOutcome, bool), UsageStoreError> {
    let valid = |s: &str| !s.trim().is_empty() && !s.contains('\0');
    if [
        &identity.target_host,
        &identity.app,
        &identity.instance_id,
        &identity.file_identity,
        &identity.native_request_id,
        &value.record.id,
    ]
    .into_iter()
    .any(|s| !valid(s))
        || identity.native_session_id.as_deref().is_some_and(|s| !valid(s))
        || value.record.sources.len() != 1
    {
        return Err(UsageStoreError::InvalidInput);
    }
    let source = &value.record.sources[0];
    if !valid(&source.source_id)
        || source.kind != identity.kind
        || source.app != identity.app
        || source.native_request_id.as_deref() != Some(identity.native_request_id.as_str())
        || source.native_session_id != identity.native_session_id
    {
        return Err(UsageStoreError::InvalidInput);
    }
    let scope_key = serde_json::to_string(&(scope, &identity.target_host))
        .map_err(|_| UsageStoreError::InvalidInput)?;
    let identity_key =
        serde_json::to_string(identity).map_err(|_| UsageStoreError::InvalidInput)?;
    let existing: Option<String> = transaction
        .prepare_cached(
            "SELECT record_id FROM usage_source_identities WHERE scope_key=?1 AND identity_key=?2 UNION ALL SELECT record_id FROM usage_archived_identities WHERE scope_key=?1 AND identity_key=?2 LIMIT 1",
        )
        .and_then(|mut statement| {
            statement.query_row(params![scope_key, identity_key], |row| row.get(0))
        })
        .optional()
        .map_err(storage_error)?;
    if let Some(record_id) = existing {
        return Ok((UsageSaveOutcome::Replayed { record_id }, false));
    }
    let matched = super::dedup::find(transaction, &scope_key, identity, value)?;
    if let Some(record_id) = matched.canonical {
        super::dedup::attach(transaction, &scope_key, &record_id, value)?;
        let archived: bool = transaction
            .prepare_cached(
                "SELECT EXISTS(SELECT 1 FROM usage_archived_records WHERE scope_key=?1 AND record_id=?2)",
            )
            .and_then(|mut statement| {
                statement.query_row(params![scope_key, record_id], |row| row.get(0))
            })
            .map_err(storage_error)?;
        let sql = if archived {
            "INSERT INTO usage_archived_identities(scope_key,identity_key,record_id) VALUES (?1,?2,?3)"
        } else {
            "INSERT INTO usage_source_identities(scope_key,identity_key,record_id) VALUES (?1,?2,?3)"
        };
        transaction
            .prepare_cached(sql)
            .and_then(|mut statement| {
                statement.execute(params![scope_key, identity_key, record_id])
            })
            .map_err(storage_error)?;
        let payload = serde_json::to_string(&value).map_err(|_| UsageStoreError::InvalidInput)?;
        super::dedup::receipt(transaction, &scope_key, &identity_key, &record_id, &payload)?;
        super::source_settings::advance_statistics_revision(
            transaction,
            scope,
            &identity.target_host,
            &identity.app,
        )?;
        return Ok((UsageSaveOutcome::Replayed { record_id }, true));
    }
    let mut value = value.clone();
    value.record.suspected_duplicate_of = matched.suspected;
    let exists: bool = transaction
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM usage_records WHERE scope_key=?1 AND record_id=?2 UNION ALL SELECT 1 FROM usage_archived_records WHERE scope_key=?1 AND record_id=?2)",
        )
        .and_then(|mut statement| {
            statement.query_row(params![scope_key, value.record.id], |row| row.get(0))
        })
        .map_err(storage_error)?;
    if exists {
        return Err(UsageStoreError::IdentityConflict);
    }
    let payload = serde_json::to_string(&value).map_err(|_| UsageStoreError::InvalidInput)?;
    let cols = materialize_record_columns(&value.record);
    transaction
        .prepare_cached(
            "INSERT INTO usage_records(
                scope_key,record_id,payload_json,error_message,
                started_at,provider_id,app,model,status,billable,cost_source
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        )
        .and_then(|mut statement| {
            statement.execute(params![
                scope_key,
                value.record.id,
                payload,
                value.failure.map(UsageFailure::message),
                cols.started_at,
                cols.provider_id,
                cols.app,
                cols.model,
                cols.status,
                cols.billable,
                cols.cost_source,
            ])
        })
        .map_err(storage_error)?;
    transaction
        .prepare_cached(
            "INSERT INTO usage_source_identities(scope_key,identity_key,record_id) VALUES (?1,?2,?3)",
        )
        .and_then(|mut statement| {
            statement.execute(params![scope_key, identity_key, value.record.id])
        })
        .map_err(storage_error)?;
    super::dedup::receipt(transaction, &scope_key, &identity_key, &value.record.id, &payload)?;
    super::source_settings::advance_statistics_revision(
        transaction,
        scope,
        &identity.target_host,
        &identity.app,
    )?;
    Ok((UsageSaveOutcome::Inserted { record_id: value.record.id.clone() }, true))
}
