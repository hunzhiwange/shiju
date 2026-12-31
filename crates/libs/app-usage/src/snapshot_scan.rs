use super::{
    cursors::{
        UsageCursor, UsageCursorError, UsageCursorKey, file_mtime_nanos, load_snapshot_cursor,
        save_usage_cursor_in_transaction,
    },
    source_settings::notify_statistics_revision_changed,
    store::{self, StoredUsageRecord, UsageSourceIdentity},
};
use rusqlite::{Connection, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use {vw_api_transport::ProjectScope, vw_api_usage::*};

const CODEX_INSERT_BATCH_SIZE: usize = 1_000;

fn check_scan_enabled(
    connection: &Connection,
    scope: &ProjectScope,
    key: &UsageCursorKey,
) -> Result<(), UsageCursorError> {
    let settings =
        super::source_settings::load_source_settings(connection, scope, &key.target_host, &key.app)
            .map_err(|_| UsageCursorError::Storage(store::UsageStoreError::StorageUnavailable))?;
    if !settings.settings.scan_enabled {
        return Err(UsageCursorError::ScanDisabled);
    }
    Ok(())
}

pub fn scan_codex(
    connection: &mut Connection,
    scope: &ProjectScope,
    key: &UsageCursorKey,
    path: &Path,
    files: Vec<PathBuf>,
) -> Result<usize, UsageCursorError> {
    if key.app != "codex" {
        return Err(UsageCursorError::InvalidRecord);
    }
    let mut lineage = super::codex_lineage::CodexLineage::new(files)?;
    scan_codex_indexed(connection, scope, key, path, &mut lineage)
}

pub fn scan_codex_indexed(
    connection: &mut Connection,
    scope: &ProjectScope,
    key: &UsageCursorKey,
    path: &Path,
    lineage: &mut super::codex_lineage::CodexLineage,
) -> Result<usize, UsageCursorError> {
    if key.app != "codex" {
        return Err(UsageCursorError::InvalidRecord);
    }
    // Phase 1 (read-only): check scan_enabled + cursor mtime/size fast-skip.
    check_scan_enabled(connection, scope, key)?;
    let old = load_snapshot_cursor(connection, scope, key)?;
    let metadata = std::fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(UsageCursorError::InvalidRecord);
    }
    let file_size = metadata.len();
    let modified_nanos = file_mtime_nanos(&metadata);
    if let Some(old_cursor) = &old
        && old_cursor.matches_file_stamp(file_size, modified_nanos)
    {
        return Ok(0);
    }

    // Phase 2 (out-of-transaction parsing): reuse lineage cache across files in the same cycle.
    let records = codex_records(lineage, path)?;
    let after_metadata = std::fs::metadata(path)?;
    if after_metadata.len() != file_size || after_metadata.modified()? != metadata.modified()? {
        return Err(UsageCursorError::SourceChangedDuringScan);
    }
    commit(connection, scope, key, records, vec![0; 32], Some(file_size), modified_nanos)
}

fn codex_records(
    lineage: &mut super::codex_lineage::CodexLineage,
    path: &Path,
) -> Result<Vec<(Option<String>, String, UsageRecord)>, UsageCursorError> {
    let records = lineage
        .project(path)?
        .into_iter()
        .map(|event| {
            let time = event
                .timestamp
                .as_deref()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .map(|t| UsageUnixSeconds(t.timestamp()))
                .ok_or(UsageCursorError::InvalidRecord)?;
            let performance = event.timing.performance(&event.usage.tokens);
            Ok((
                event.session_id,
                format!("line:{}", event.line_number),
                UsageRecord {
                    id: String::new(),
                    started_at_unix_seconds: time,
                    provider: UsageProvider::Unknown,
                    sources: Vec::new(),
                    models: UsageModels {
                        request_model: event.request_model,
                        response_model: event.usage.response_model.clone(),
                        pricing_model: event.pricing_model,
                        pricing_multiplier: None,
                        multiplier_basis: None,
                    },
                    status: UsageRequestStatus::Succeeded,
                    billable: event.usage.has_billable_tokens(),
                    tokens: Some(event.usage.tokens),
                    cost: UsageCost { source: UsageCostSource::Unknown, amount_usd: None },
                    performance,
                    suspected_duplicate_of: None,
                },
            ))
        })
        .collect::<Result<Vec<_>, UsageCursorError>>()?;
    Ok(records)
}

pub fn replay_codex(
    writer: &super::codex_rebuild::CodexRebuildWriter<'_, '_>,
    lineage: &mut super::codex_lineage::CodexLineage,
    key: &UsageCursorKey,
    path: &Path,
) -> Result<(), super::codex_rebuild::CodexRebuildError> {
    use super::codex_rebuild::CodexRebuildError as E;
    for (session, request, mut record) in
        codex_records(lineage, path).map_err(|_| E::ReplayFailed)?
    {
        let identity = UsageSourceIdentity {
            target_host: key.target_host.clone(),
            app: key.app.clone(),
            instance_id: key.instance_id.clone(),
            file_identity: key.file_identity.clone(),
            kind: UsageSourceKind::Native,
            native_session_id: session.clone(),
            native_request_id: request.clone(),
        };
        let encoded = serde_json::to_vec(&identity).map_err(|_| E::ReplayFailed)?;
        record.id = format!("{}:{}", key.app, hex::encode(Sha256::digest(encoded)));
        record.sources.push(UsageSourceRef {
            source_id: record.id.clone(),
            kind: UsageSourceKind::Native,
            app: key.app.clone(),
            native_session_id: session,
            native_request_id: Some(request),
        });
        writer.save(&identity, &StoredUsageRecord { record, status_code: None, failure: None })?;
    }
    Ok(())
}

pub fn scan_pi(
    connection: &mut Connection,
    scope: &ProjectScope,
    key: &UsageCursorKey,
    path: &Path,
) -> Result<usize, UsageCursorError> {
    if !matches!(key.app.as_str(), "pi" | "omp") {
        return Err(UsageCursorError::InvalidRecord);
    }
    // Phase 1 (read-only): check scan_enabled + cursor mtime/size fast-skip.
    check_scan_enabled(connection, scope, key)?;
    let old = load_snapshot_cursor(connection, scope, key)?;
    let metadata = std::fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(UsageCursorError::InvalidRecord);
    }
    let file_size = metadata.len();
    let modified_nanos = file_mtime_nanos(&metadata);
    if let Some(old_cursor) = &old
        && old_cursor.matches_file_stamp(file_size, modified_nanos)
    {
        return Ok(0);
    }

    // Phase 2 (out-of-transaction parsing).
    let snapshot = match key.app.as_str() {
        "pi" => super::pi::parse_file(path)?,
        "omp" => super::omp::parse_file(path)?,
        _ => return Err(UsageCursorError::InvalidRecord),
    };
    let tail_fingerprint = if snapshot.revision.tail_fingerprint.len() == 32 {
        snapshot.revision.tail_fingerprint
    } else {
        vec![0; 32]
    };
    let snapshot_modified = snapshot
        .revision
        .modified_nanos
        .and_then(|nanos| i64::try_from(nanos).ok())
        .or(modified_nanos);
    let snapshot_size = snapshot.revision.file_size;
    let records = snapshot
        .messages
        .into_iter()
        .map(|message| {
            let time = message.timestamp.ok_or(UsageCursorError::InvalidRecord)?;
            let billable = [
                &message.tokens.input,
                &message.tokens.output,
                &message.tokens.reasoning,
                &message.tokens.cache_read,
                &message.tokens.cache_creation,
            ]
            .into_iter()
            .any(|n| n.is_some_and(|n| n > 0));
            Ok((
                Some(message.session_id),
                message.request_id,
                UsageRecord {
                    id: String::new(),
                    started_at_unix_seconds: time,
                    provider: message.provider,
                    sources: Vec::new(),
                    models: UsageModels {
                        request_model: Some(message.request_model),
                        response_model: Some(message.response_model),
                        pricing_model: None,
                        pricing_multiplier: None,
                        multiplier_basis: None,
                    },
                    status: if message.failed {
                        UsageRequestStatus::Failed
                    } else {
                        UsageRequestStatus::Succeeded
                    },
                    billable,
                    tokens: Some(message.tokens),
                    cost: message.cost,
                    performance: UsagePerformance {
                        first_token_ms: None,
                        latency_ms: None,
                        output_tokens_per_second: None,
                    },
                    suspected_duplicate_of: None,
                },
            ))
        })
        .collect::<Result<Vec<_>, UsageCursorError>>()?;
    commit(
        connection,
        scope,
        key,
        records,
        tail_fingerprint,
        Some(snapshot_size),
        snapshot_modified,
    )
}

fn commit(
    connection: &mut Connection,
    scope: &ProjectScope,
    key: &UsageCursorKey,
    records: Vec<(Option<String>, String, UsageRecord)>,
    tail_fingerprint: Vec<u8>,
    file_size: Option<u64>,
    modified_nanos: Option<i64>,
) -> Result<usize, UsageCursorError> {
    let batch_size =
        if key.app == "codex" { CODEX_INSERT_BATCH_SIZE } else { records.len().max(1) };
    let cursor = UsageCursor {
        byte_offset: 0,
        line_offset: 0,
        tail_fingerprint,
        parser_state: Some("snapshot-receipts-v1".into()),
        modified_nanos,
        file_size,
    };
    // Prepare record identities and IDs outside the write transaction.
    let prepared: Vec<(UsageSourceIdentity, StoredUsageRecord)> = records
        .into_iter()
        .map(|(session, request, mut record)| {
            let identity = UsageSourceIdentity {
                target_host: key.target_host.clone(),
                app: key.app.clone(),
                instance_id: key.instance_id.clone(),
                file_identity: key.file_identity.clone(),
                kind: UsageSourceKind::Native,
                native_session_id: session.clone(),
                native_request_id: request.clone(),
            };
            let encoded =
                serde_json::to_vec(&identity).map_err(|_| UsageCursorError::InvalidRecord)?;
            record.id = format!("{}:{}", key.app, hex::encode(Sha256::digest(encoded)));
            record.sources.push(UsageSourceRef {
                source_id: record.id.clone(),
                kind: UsageSourceKind::Native,
                app: key.app.clone(),
                native_session_id: session,
                native_request_id: Some(request),
            });
            Ok((identity, StoredUsageRecord { record, status_code: None, failure: None }))
        })
        .collect::<Result<Vec<_>, UsageCursorError>>()?;

    let mut prepared = prepared.into_iter();
    let mut imported = 0;
    loop {
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| UsageCursorError::Storage(store::UsageStoreError::StorageUnavailable))?;
        check_scan_enabled(&tx, scope, key)?;
        let mut batch_imported = 0;
        for (identity, stored) in prepared.by_ref().take(batch_size) {
            if matches!(
                store::save_usage_record_in_transaction(&tx, scope, &identity, &stored)?,
                store::UsageSaveOutcome::Inserted { .. }
            ) {
                batch_imported += 1;
            }
        }
        let finished = prepared.len() == 0;
        if finished {
            save_usage_cursor_in_transaction(&tx, scope, key, &cursor)?;
        }
        tx.commit()
            .map_err(|_| UsageCursorError::Storage(store::UsageStoreError::StorageUnavailable))?;
        imported += batch_imported;
        if batch_imported > 0 {
            notify_statistics_revision_changed();
        }
        if finished {
            return Ok(imported);
        }
    }
}
