use std::fs::{File, Metadata};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::time::UNIX_EPOCH;

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use vw_api_transport::id::ProjectScope;

use super::store::{
    StoredUsageRecord, UsageSourceIdentity, UsageStoreError,
    save_usage_record_in_transaction_tracked,
};

const TAIL_BYTES: u64 = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageCursorKey {
    pub target_host: String,
    pub app: String,
    pub instance_id: String,
    pub file_identity: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageCursor {
    pub byte_offset: u64,
    pub line_offset: u64,
    pub tail_fingerprint: Vec<u8>,
    pub parser_state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified_nanos: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_size: Option<u64>,
}

impl UsageCursor {
    pub fn matches_file_stamp(&self, file_size: u64, modified_nanos: Option<i64>) -> bool {
        self.file_size == Some(file_size)
            && modified_nanos.is_some()
            && self.modified_nanos == modified_nanos
    }
}

pub fn file_mtime_nanos(metadata: &Metadata) -> Option<i64> {
    let modified = metadata.modified().ok()?;
    match modified.duration_since(UNIX_EPOCH) {
        Ok(duration) => i64::try_from(duration.as_nanos()).ok(),
        Err(error) => i64::try_from(error.duration().as_nanos()).ok().and_then(i64::checked_neg),
    }
}

#[derive(Debug)]
pub enum UsageCursorError {
    Storage(UsageStoreError),
    Io(std::io::Error),
    InvalidCursor,
    ScanDisabled,
    InvalidRecord,
    SourceChangedDuringScan,
}

impl std::fmt::Display for UsageCursorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Storage(_) => "Usage cursor storage unavailable",
            Self::Io(_) => "Usage source read failed",
            Self::ScanDisabled => "Usage source scanning is disabled",
            Self::InvalidCursor => "Invalid usage cursor",
            Self::InvalidRecord => "Invalid usage source record",
            Self::SourceChangedDuringScan => "Usage source changed during scan",
        })
    }
}
impl std::error::Error for UsageCursorError {}
impl From<std::io::Error> for UsageCursorError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}
impl From<UsageStoreError> for UsageCursorError {
    fn from(value: UsageStoreError) -> Self {
        Self::Storage(value)
    }
}
fn storage(_: rusqlite::Error) -> UsageCursorError {
    UsageCursorError::Storage(UsageStoreError::StorageUnavailable)
}

pub fn initialize_usage_cursors(connection: &Connection) -> Result<(), UsageCursorError> {
    connection
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS usage_scan_cursors (
            cursor_key TEXT PRIMARY KEY NOT NULL,
            payload_json TEXT NOT NULL
        );",
        )
        .map_err(storage)
}

fn key(scope: &ProjectScope, source: &UsageCursorKey) -> Result<String, UsageCursorError> {
    if [&source.target_host, &source.app, &source.instance_id, &source.file_identity]
        .into_iter()
        .any(|s| s.trim().is_empty() || s.contains('\0'))
    {
        return Err(UsageCursorError::InvalidCursor);
    }
    serde_json::to_string(&(scope, source)).map_err(|_| UsageCursorError::InvalidCursor)
}

pub fn load_usage_cursor(
    connection: &Connection,
    scope: &ProjectScope,
    source: &UsageCursorKey,
) -> Result<Option<UsageCursor>, UsageCursorError> {
    let cursor_key = key(scope, source)?;
    let payload: Option<String> = connection
        .prepare_cached("SELECT payload_json FROM usage_scan_cursors WHERE cursor_key=?1")
        .and_then(|mut statement| statement.query_row([cursor_key], |row| row.get(0)).optional())
        .map_err(storage)?;
    payload
        .map(|value| {
            let cursor: UsageCursor =
                serde_json::from_str(&value).map_err(|_| UsageCursorError::InvalidCursor)?;
            if cursor.tail_fingerprint.len() != 32 || cursor.line_offset > cursor.byte_offset {
                return Err(UsageCursorError::InvalidCursor);
            }
            Ok(cursor)
        })
        .transpose()
}

pub fn load_snapshot_cursor(
    connection: &Connection,
    scope: &ProjectScope,
    source: &UsageCursorKey,
) -> Result<Option<UsageCursor>, UsageCursorError> {
    let cursor_key = key(scope, source)?;
    let payload: Option<String> = connection
        .prepare_cached("SELECT payload_json FROM usage_scan_cursors WHERE cursor_key=?1")
        .and_then(|mut statement| statement.query_row([cursor_key], |row| row.get(0)).optional())
        .map_err(storage)?;
    payload
        .map(|value| {
            let cursor: UsageCursor =
                serde_json::from_str(&value).map_err(|_| UsageCursorError::InvalidCursor)?;
            let legacy_snapshot = cursor.tail_fingerprint.is_empty()
                && cursor.parser_state.as_deref() == Some("snapshot-receipts-v1");
            if (!legacy_snapshot && cursor.tail_fingerprint.len() != 32)
                || cursor.line_offset > cursor.byte_offset
            {
                return Err(UsageCursorError::InvalidCursor);
            }
            Ok(cursor)
        })
        .transpose()
}

pub fn save_usage_cursor_in_transaction(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    source: &UsageCursorKey,
    cursor: &UsageCursor,
) -> Result<(), UsageCursorError> {
    let cursor_key = key(scope, source)?;
    let payload = serde_json::to_string(cursor).map_err(|_| UsageCursorError::InvalidCursor)?;
    transaction
        .prepare_cached(
            "INSERT INTO usage_scan_cursors(cursor_key,payload_json) VALUES (?1,?2)
             ON CONFLICT(cursor_key) DO UPDATE SET payload_json=excluded.payload_json",
        )
        .and_then(|mut statement| statement.execute(params![cursor_key, payload]))
        .map_err(storage)?;
    Ok(())
}

fn fingerprint(file: &mut File, end: u64) -> Result<Vec<u8>, UsageCursorError> {
    let length = end.min(TAIL_BYTES);
    file.seek(SeekFrom::Start(end - length))?;
    let mut bytes = vec![0; length as usize];
    file.read_exact(&mut bytes)?;
    let mut digest = Sha256::new();
    digest.update(b"shiju-usage-cursor-v1");
    digest.update(&bytes);
    Ok(digest.finalize().to_vec())
}

#[derive(Debug)]
pub struct UsageScanOutcome {
    pub cursor: UsageCursor,
    pub records: usize,
    pub history_changed: bool,
}

pub fn scan_usage_file<F>(
    connection: &mut Connection,
    scope: &ProjectScope,
    source: &UsageCursorKey,
    file: &mut File,
    parse: F,
) -> Result<UsageScanOutcome, UsageCursorError>
where
    F: FnMut(
        &[u8],
        &mut Option<String>,
    ) -> Result<Vec<(UsageSourceIdentity, StoredUsageRecord)>, UsageCursorError>,
{
    scan_usage_file_with_finish(connection, scope, source, file, parse, |_| Ok(Vec::new()))
}

pub fn scan_usage_file_with_finish<F, G>(
    connection: &mut Connection,
    scope: &ProjectScope,
    source: &UsageCursorKey,
    file: &mut File,
    mut parse: F,
    finish: G,
) -> Result<UsageScanOutcome, UsageCursorError>
where
    F: FnMut(
        &[u8],
        &mut Option<String>,
    ) -> Result<Vec<(UsageSourceIdentity, StoredUsageRecord)>, UsageCursorError>,
    G: FnOnce(
        &mut Option<String>,
    ) -> Result<Vec<(UsageSourceIdentity, StoredUsageRecord)>, UsageCursorError>,
{
    let cursor_key = key(scope, source)?;
    // Phase 1 (read-only): check settings + cursor and fast-skip unchanged files with 0 write lock.
    let settings = super::source_settings::load_source_settings(
        connection,
        scope,
        &source.target_host,
        &source.app,
    )
    .map_err(|_| UsageStoreError::StorageUnavailable)?;
    if !settings.settings.scan_enabled {
        return Err(UsageCursorError::ScanDisabled);
    }
    let old = load_usage_cursor(connection, scope, source)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(UsageCursorError::InvalidRecord);
    }
    let length = metadata.len();
    let modified_nanos = file_mtime_nanos(&metadata);
    if let Some(old_cursor) = &old
        && old_cursor.matches_file_stamp(length, modified_nanos)
    {
        return Ok(UsageScanOutcome {
            cursor: old_cursor.clone(),
            records: 0,
            history_changed: false,
        });
    }

    // Phase 2 (out-of-transaction I/O + parsing).
    let history_changed = match &old {
        Some(cursor) if cursor.byte_offset > length => true,
        Some(cursor) => fingerprint(file, cursor.byte_offset)? != cursor.tail_fingerprint,
        None => false,
    };
    let mut cursor = if history_changed {
        UsageCursor {
            byte_offset: 0,
            line_offset: 0,
            tail_fingerprint: Vec::new(),
            parser_state: None,
            modified_nanos: None,
            file_size: None,
        }
    } else {
        old.clone().unwrap_or(UsageCursor {
            byte_offset: 0,
            line_offset: 0,
            tail_fingerprint: Vec::new(),
            parser_state: None,
            modified_nanos: None,
            file_size: None,
        })
    };
    file.seek(SeekFrom::Start(cursor.byte_offset))?;
    let mut pending = Vec::new();
    {
        let mut reader = BufReader::new((&mut *file).take(length - cursor.byte_offset));
        let mut line = Vec::new();
        loop {
            line.clear();
            if reader.read_until(b'\n', &mut line)? == 0 || line.last() != Some(&b'\n') {
                break;
            }
            if !history_changed {
                for (identity, record) in parse(&line, &mut cursor.parser_state)? {
                    if identity.target_host != source.target_host
                        || identity.app != source.app
                        || identity.instance_id != source.instance_id
                        || identity.file_identity != source.file_identity
                    {
                        return Err(UsageCursorError::InvalidRecord);
                    }
                    pending.push((identity, record));
                }
            }
            cursor.byte_offset += line.len() as u64;
            cursor.line_offset += 1;
        }
    }
    if !history_changed {
        for (identity, record) in finish(&mut cursor.parser_state)? {
            if identity.target_host != source.target_host
                || identity.app != source.app
                || identity.instance_id != source.instance_id
                || identity.file_identity != source.file_identity
            {
                return Err(UsageCursorError::InvalidRecord);
            }
            pending.push((identity, record));
        }
    }
    let after_metadata = file.metadata()?;
    if after_metadata.len() < length || after_metadata.modified()? != metadata.modified()? {
        return Err(UsageCursorError::SourceChangedDuringScan);
    }
    cursor.tail_fingerprint = fingerprint(file, cursor.byte_offset)?;
    cursor.file_size = Some(length);
    cursor.modified_nanos = modified_nanos;
    if !history_changed
        && let Some(old_cursor) = &old
        && fingerprint(file, old_cursor.byte_offset)? != old_cursor.tail_fingerprint
    {
        return Err(UsageCursorError::SourceChangedDuringScan);
    }
    if !history_changed && pending.is_empty() && old.as_ref() == Some(&cursor) {
        return Ok(UsageScanOutcome { cursor, records: 0, history_changed: false });
    }

    // Short immediate write transaction for parsed records + cursor commit.
    let transaction =
        connection.transaction_with_behavior(TransactionBehavior::Immediate).map_err(storage)?;
    let settings = super::source_settings::load_source_settings(
        &transaction,
        scope,
        &source.target_host,
        &source.app,
    )
    .map_err(|_| UsageStoreError::StorageUnavailable)?;
    if !settings.settings.scan_enabled {
        return Err(UsageCursorError::ScanDisabled);
    }
    let mut records = 0;
    let mut revision_advanced = false;
    for (identity, record) in &pending {
        let (_, advanced) =
            save_usage_record_in_transaction_tracked(&transaction, scope, identity, record)?;
        revision_advanced |= advanced;
        records += 1;
    }
    let payload = serde_json::to_string(&cursor).map_err(|_| UsageCursorError::InvalidCursor)?;
    transaction
        .prepare_cached(
            "INSERT INTO usage_scan_cursors(cursor_key,payload_json) VALUES (?1,?2)
             ON CONFLICT(cursor_key) DO UPDATE SET payload_json=excluded.payload_json",
        )
        .and_then(|mut statement| statement.execute(params![cursor_key, payload]))
        .map_err(storage)?;
    transaction.commit().map_err(storage)?;
    if revision_advanced {
        super::source_settings::notify_statistics_revision_changed();
    }
    Ok(UsageScanOutcome { cursor, records, history_changed })
}
