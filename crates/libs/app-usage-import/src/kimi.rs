use super::{
    cost::{ModelPricing, calculate},
    cursors::{
        UsageCursor, UsageCursorError, UsageCursorKey, file_mtime_nanos, load_usage_cursor,
        save_usage_cursor_in_transaction,
    },
    source_settings::notify_statistics_revision_changed,
    store::{
        StoredUsageRecord, UsageSaveOutcome, UsageSourceIdentity, UsageStoreError,
        save_usage_record_in_transaction, update_usage_record_payload,
    },
};
use app_session_native::kimi_requests::{RequestIndex, RequestInfo, timestamp_ms};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
};
use {vw_api_transport::id::ProjectScope, vw_api_usage::*};

#[derive(Debug, Default)]
pub struct KimiScanOutcome {
    pub imported: usize,
    pub refreshed: usize,
    pub replayed: usize,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct KimiCursorState {
    records: usize,
}

fn invalid() -> UsageCursorError {
    UsageCursorError::InvalidRecord
}
fn storage(_: rusqlite::Error) -> UsageCursorError {
    UsageStoreError::StorageUnavailable.into()
}
fn measurement(value: i64) -> UsageMeasurement {
    UsageMeasurement { value: value as f64, kind: UsageMeasurementKind::Estimated }
}
fn completed_ms(started: i64, latency: i64, committed: i64) -> i64 {
    started.saturating_add(latency).min(committed)
}

fn cached_record_count(cursor: &UsageCursor) -> usize {
    cursor
        .parser_state
        .as_deref()
        .and_then(|raw| serde_json::from_str::<KimiCursorState>(raw).ok())
        .map_or(0, |state| state.records)
}

pub fn scan_kimi_file(
    connection: &mut Connection,
    scope: &ProjectScope,
    source: &UsageCursorKey,
    file: &mut File,
    session: &str,
    agent: &str,
    mut lookup_price: impl FnMut(&str) -> Result<Option<ModelPricing>, UsageCursorError>,
) -> Result<KimiScanOutcome, UsageCursorError> {
    if source.app != "kimi"
        || [
            source.target_host.as_str(),
            source.instance_id.as_str(),
            source.file_identity.as_str(),
            session,
            agent,
        ]
        .into_iter()
        .any(|s| s.trim().is_empty() || s.contains('\0'))
    {
        return Err(invalid());
    }

    // Phase 1 (read-only): check scan_enabled + cursor mtime/size fast-skip.
    let settings = super::source_settings::load_source_settings(
        connection,
        scope,
        &source.target_host,
        "kimi",
    )
    .map_err(|_| UsageStoreError::StorageUnavailable)?;
    if !settings.settings.scan_enabled {
        return Err(UsageCursorError::ScanDisabled);
    }
    let old = load_usage_cursor(connection, scope, source)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > 128 * 1024 * 1024 {
        return Err(invalid());
    }
    let file_size = metadata.len();
    let modified_nanos = file_mtime_nanos(&metadata);
    if let Some(old_cursor) = &old
        && old_cursor.matches_file_stamp(file_size, modified_nanos)
    {
        return Ok(KimiScanOutcome {
            imported: 0,
            refreshed: 0,
            replayed: cached_record_count(old_cursor),
        });
    }

    // Phase 2 (out-of-transaction I/O + parsing + pricing).
    file.seek(SeekFrom::Start(0))?;
    let mut requests =
        if agent == "main" { RequestIndex::default() } else { RequestIndex::for_agent(agent) };
    let mut pending_raw = Vec::new();
    let mut bytes = 0u64;
    let mut lines = 0u64;
    {
        let mut reader = BufReader::new((&mut *file).take(file_size));
        let mut line = Vec::new();
        loop {
            line.clear();
            if reader.read_until(b'\n', &mut line)? == 0 || line.last() != Some(&b'\n') {
                break;
            }
            bytes += line.len() as u64;
            lines += 1;
            let Ok(record) = serde_json::from_slice::<Value>(&line) else {
                continue;
            };
            requests.observe(&record);
            if record["agentId"].as_str().is_some_and(|id| id != agent) {
                continue;
            }
            let (meta, usage) = if agent == "main" {
                if !matches!(
                    record["type"].as_str(),
                    Some("agent.message.appended" | "human.agent.message.appended")
                ) || record.pointer("/message/message/role").and_then(Value::as_str)
                    != Some("assistant")
                {
                    continue;
                }
                let meta = &record["message"]["meta"];
                (meta.clone(), meta["usage"].clone())
            } else {
                let event = &record["event"];
                if record["type"] != "context.append_loop_event" || event["type"] != "step.end" {
                    continue;
                }
                (
                    serde_json::json!({"messageId": event["messageId"], "model":{"provider":"subagent"}}),
                    event["usage"].clone(),
                )
            };
            if !usage.is_object() {
                continue;
            }
            let counter = |name: &str| -> Result<Option<u64>, UsageCursorError> {
                match usage.get(name) {
                    None | Some(Value::Null) => Ok(None),
                    Some(value) => value.as_u64().map(Some).ok_or_else(invalid),
                }
            };
            let tokens = UsageTokens {
                input: counter("inputOther")?,
                output: counter("output")?,
                cache_read: counter("inputCacheRead")?,
                cache_creation: counter("inputCacheCreation")?,
                reasoning: None,
                cache_creation_1h: None,
                input_semantics: UsageInputSemantics::Fresh,
                reasoning_semantics: UsageReasoningSemantics::IncludedInOutput,
            };
            if ![tokens.input, tokens.output, tokens.cache_read, tokens.cache_creation]
                .into_iter()
                .flatten()
                .any(|n| n > 0)
            {
                continue;
            }
            let Some(committed) = timestamp_ms(&record["time"]) else {
                continue;
            };
            let id = meta["messageId"]
                .as_str()
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    hex::encode(Sha256::digest(record.to_string().as_bytes())).to_string()
                });
            pending_raw.push((id, meta, tokens, committed));
        }
    }

    let after_meta = file.metadata()?;
    if after_meta.len() != file_size || after_meta.modified()? != metadata.modified()? {
        return Err(UsageCursorError::SourceChangedDuringScan);
    }
    let tail_len = bytes.min(4096);
    file.seek(SeekFrom::Start(bytes - tail_len))?;
    let mut tail = vec![0; tail_len as usize];
    file.read_exact(&mut tail)?;
    let mut fingerprint = Sha256::new();
    fingerprint.update(b"shiju-usage-cursor-v1");
    fingerprint.update(&tail);
    let tail_fingerprint = fingerprint.finalize().to_vec();

    if let Some(old_cursor) = &old
        && old_cursor.byte_offset == bytes
        && old_cursor.line_offset == lines
        && old_cursor.tail_fingerprint == tail_fingerprint
    {
        let record_count = pending_raw.len();
        let cursor = UsageCursor {
            byte_offset: bytes,
            line_offset: lines,
            tail_fingerprint,
            parser_state: Some(
                serde_json::to_string(&KimiCursorState { records: record_count })
                    .map_err(|_| invalid())?,
            ),
            modified_nanos,
            file_size: Some(file_size),
        };
        if old_cursor != &cursor {
            let tx = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            save_usage_cursor_in_transaction(&tx, scope, source, &cursor)?;
            tx.commit().map_err(storage)?;
        }
        return Ok(KimiScanOutcome { imported: 0, refreshed: 0, replayed: record_count });
    }

    let record_count = pending_raw.len();
    let mut prepared = Vec::with_capacity(record_count);
    for (id, meta, tokens, committed) in pending_raw {
        let model = requests.model(&meta).map(str::to_owned);
        let info = requests.get(&meta).cloned();
        let latency = info.as_ref().map_or(0, |info| info.latency_ms);
        let first = info.as_ref().and_then(|info| info.first_token_ms).filter(|n| *n <= latency);
        let pricing = match model.as_deref() {
            Some(model) => lookup_price(model)?,
            None => None,
        };
        let cost =
            calculate(&tokens, pricing.as_ref(), Some(Decimal::ONE)).map_err(|_| invalid())?;
        let priced = cost.is_some();
        let identity = UsageSourceIdentity {
            target_host: source.target_host.clone(),
            app: source.app.clone(),
            instance_id: source.instance_id.clone(),
            file_identity: source.file_identity.clone(),
            kind: UsageSourceKind::Native,
            native_session_id: Some(session.into()),
            native_request_id: format!("{agent}:{id}"),
        };
        let record_id = format!(
            "kimi:{}",
            hex::encode(Sha256::digest(
                serde_json::to_vec(&(scope, &identity)).map_err(|_| invalid())?
            ))
        );
        let value = StoredUsageRecord {
            record: UsageRecord {
                id: record_id.clone(),
                started_at_unix_seconds: UsageUnixSeconds(
                    info.as_ref()
                        .and_then(|i| i.request_ms)
                        .map_or(committed, |start| completed_ms(start, latency, committed))
                        / 1000,
                ),
                provider: UsageProvider::Unknown,
                sources: vec![UsageSourceRef {
                    source_id: record_id,
                    kind: UsageSourceKind::Native,
                    app: "kimi".into(),
                    native_session_id: Some(session.into()),
                    native_request_id: Some(identity.native_request_id.clone()),
                }],
                models: UsageModels {
                    request_model: model.clone(),
                    response_model: model.clone(),
                    pricing_model: priced.then_some(model).flatten(),
                    pricing_multiplier: priced.then(|| "1".into()),
                    multiplier_basis: priced.then(|| "Kimi committed usage pricing".into()),
                },
                tokens: Some(tokens),
                billable: true,
                status: UsageRequestStatus::Succeeded,
                cost: cost
                    .map(|c| c.to_usage_cost())
                    .unwrap_or(UsageCost { source: UsageCostSource::Unknown, amount_usd: None }),
                performance: UsagePerformance {
                    first_token_ms: first.map(measurement),
                    latency_ms: (latency > 0).then(|| measurement(latency)),
                    output_tokens_per_second: None,
                },
                suspected_duplicate_of: None,
            },
            status_code: None,
            failure: None,
        };
        prepared.push((identity, value, info, committed));
    }

    // Short immediate write transaction.
    let tx =
        connection.transaction_with_behavior(TransactionBehavior::Immediate).map_err(storage)?;
    let settings =
        super::source_settings::load_source_settings(&tx, scope, &source.target_host, "kimi")
            .map_err(|_| UsageStoreError::StorageUnavailable)?;
    if !settings.settings.scan_enabled {
        return Err(UsageCursorError::ScanDisabled);
    }
    let mut outcome = KimiScanOutcome::default();
    for (identity, value, info, committed) in &prepared {
        match save_usage_record_in_transaction(&tx, scope, identity, value)? {
            UsageSaveOutcome::Inserted { .. } => outcome.imported += 1,
            UsageSaveOutcome::Replayed { record_id } => {
                if refresh_existing(
                    &tx,
                    scope,
                    identity,
                    &record_id,
                    value,
                    info.as_ref(),
                    *committed,
                )? {
                    outcome.refreshed += 1;
                } else {
                    outcome.replayed += 1;
                }
            }
        }
    }
    let cursor = UsageCursor {
        byte_offset: bytes,
        line_offset: lines,
        tail_fingerprint,
        parser_state: Some(
            serde_json::to_string(&KimiCursorState { records: record_count })
                .map_err(|_| invalid())?,
        ),
        modified_nanos,
        file_size: Some(file_size),
    };
    save_usage_cursor_in_transaction(&tx, scope, source, &cursor)?;
    tx.commit().map_err(storage)?;
    if outcome.imported > 0 || outcome.refreshed > 0 {
        notify_statistics_revision_changed();
    }
    Ok(outcome)
}

fn refresh_existing(
    tx: &Transaction<'_>,
    scope: &ProjectScope,
    identity: &UsageSourceIdentity,
    record_id: &str,
    incoming: &StoredUsageRecord,
    info: Option<&RequestInfo>,
    committed: i64,
) -> Result<bool, UsageCursorError> {
    let scope_key =
        serde_json::to_string(&(scope, &identity.target_host)).map_err(|_| invalid())?;
    let payload: Option<String> = tx
        .prepare_cached(
            "SELECT payload_json FROM usage_records WHERE scope_key=?1 AND record_id=?2",
        )
        .and_then(|mut stmt| {
            stmt.query_row(params![scope_key, record_id], |row| row.get(0)).optional()
        })
        .map_err(storage)?;
    let Some(payload) = payload else {
        return Ok(false);
    };
    let mut old: StoredUsageRecord = serde_json::from_str(&payload).map_err(|_| invalid())?;
    let before = serde_json::to_value(&old).map_err(|_| invalid())?;
    if incoming.record.models.response_model.is_some() {
        old.record.models.request_model = incoming.record.models.request_model.clone();
        old.record.models.response_model = incoming.record.models.response_model.clone();
        if old.record.cost.source != UsageCostSource::Native
            && incoming.record.cost.source != UsageCostSource::Unknown
        {
            old.record.cost = incoming.record.cost.clone();
            old.record.models.pricing_model = incoming.record.models.pricing_model.clone();
            old.record.models.pricing_multiplier =
                incoming.record.models.pricing_multiplier.clone();
            old.record.models.multiplier_basis = incoming.record.models.multiplier_basis.clone();
        }
    }
    let performance = &mut old.record.performance;
    if let Some(latency) = &incoming.record.performance.latency_ms
        && (performance.first_token_ms.is_none()
            || incoming.record.performance.first_token_ms.is_some())
    {
        performance.latency_ms = Some(latency.clone());
    }
    if incoming.record.performance.first_token_ms.is_some() {
        performance.first_token_ms = incoming.record.performance.first_token_ms.clone();
    }
    if let Some(start) = info.and_then(|i| i.request_ms) {
        let latency = performance.latency_ms.as_ref().map_or(0, |n| n.value as i64);
        old.record.started_at_unix_seconds =
            UsageUnixSeconds(completed_ms(start, latency, committed) / 1000);
    }
    if serde_json::to_value(&old).map_err(|_| invalid())? == before {
        return Ok(false);
    }
    let updated_payload = serde_json::to_string(&old).map_err(|_| invalid())?;
    update_usage_record_payload(tx, &scope_key, record_id, &old, &updated_payload)?;
    super::source_settings::advance_statistics_revision(tx, scope, &identity.target_host, "kimi")?;
    Ok(true)
}
