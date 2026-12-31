use super::{
    agy_native,
    cost::{ModelPricing, calculate},
    cursors::{
        UsageCursor, UsageCursorError, UsageCursorKey, file_mtime_nanos, load_usage_cursor,
        save_usage_cursor_in_transaction,
    },
    source_settings::notify_statistics_revision_changed,
    store::{
        StoredUsageRecord, UsageSaveOutcome, UsageSourceIdentity, UsageStoreError,
        save_usage_record_in_transaction,
    },
};
use rusqlite::{Connection, TransactionBehavior};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use {vw_api_transport::id::ProjectScope, vw_api_usage::*};

#[derive(Debug)]
pub enum AgyScanError {
    SourceUnavailable,
    Projection(UsageCursorError),
}
impl std::fmt::Display for AgyScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::SourceUnavailable => "Antigravity usage source unavailable",
            Self::Projection(_) => "Antigravity usage projection failed",
        })
    }
}
impl std::error::Error for AgyScanError {}
impl From<UsageCursorError> for AgyScanError {
    fn from(error: UsageCursorError) -> Self {
        Self::Projection(error)
    }
}
impl From<UsageStoreError> for AgyScanError {
    fn from(error: UsageStoreError) -> Self {
        Self::Projection(error.into())
    }
}
fn invalid() -> AgyScanError {
    UsageCursorError::InvalidRecord.into()
}
fn storage(_: rusqlite::Error) -> AgyScanError {
    UsageStoreError::StorageUnavailable.into()
}

#[derive(Debug, Default)]
pub struct AgyScanOutcome {
    pub imported: usize,
    pub replayed: usize,
    pub deferred: usize,
    pub estimated_models: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct FileStampPair {
    size: u64,
    mtime_ns: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct AgyCursorState {
    companion_db: Option<FileStampPair>,
    companion_wal: Option<FileStampPair>,
}

fn companion_state(transcript: &Path) -> AgyCursorState {
    let companion_db_path =
        transcript.parent().and_then(Path::parent).and_then(Path::parent).and_then(|session| {
            let root = session
                .parent()
                .filter(|brain| brain.file_name().is_some_and(|name| name == "brain"))
                .and_then(Path::parent)?;
            let id = session.file_name()?;
            Some(root.join("conversations").join(id).with_extension("db"))
        });
    let stamp = |path: &Path| -> Option<FileStampPair> {
        let meta = std::fs::metadata(path).ok()?;
        meta.is_file()
            .then(|| FileStampPair { size: meta.len(), mtime_ns: file_mtime_nanos(&meta) })
    };
    let Some(db_path) = companion_db_path else {
        return AgyCursorState { companion_db: None, companion_wal: None };
    };
    let mut wal_os = db_path.as_os_str().to_os_string();
    wal_os.push("-wal");
    let wal_path = std::path::PathBuf::from(wal_os);
    AgyCursorState { companion_db: stamp(&db_path), companion_wal: stamp(&wal_path) }
}

fn known(model: &str) -> Option<String> {
    let model = model.trim();
    (!super::model_names::is_placeholder_pricing_model(model) && !model.contains('\0'))
        .then(|| model.to_owned())
}
fn selection(content: &str) -> Option<String> {
    let rest = &content[content.find("Model Selection")?..];
    let tail = &rest[rest.find(" to ")? + 4..];
    let end = tail
        .find(". ")
        .or_else(|| tail.find('\n'))
        .or_else(|| tail.find('`'))
        .unwrap_or(tail.len());
    known(&tail[..end])
}
fn pricing_id(model: &str) -> String {
    model.trim().to_ascii_lowercase().replace(" (", "-").replace(')', "").replace(' ', "-")
}
fn measured(value: i64) -> UsageMeasurement {
    UsageMeasurement { value: value as f64, kind: UsageMeasurementKind::Measured }
}

pub fn scan_agy_transcript(
    ledger: &mut Connection,
    scope: &ProjectScope,
    source: &UsageCursorKey,
    transcript: &Path,
    mut lookup_price: impl FnMut(&str) -> Result<Option<ModelPricing>, UsageCursorError>,
) -> Result<AgyScanOutcome, AgyScanError> {
    if source.app != "agy"
        || [&source.target_host, &source.instance_id, &source.file_identity]
            .into_iter()
            .any(|s| s.trim().is_empty() || s.contains('\0'))
    {
        return Err(invalid());
    }
    if transcript.file_name().is_none_or(|name| name != "transcript_full.jsonl")
        || transcript.parent().and_then(Path::file_name).is_none_or(|name| name != "logs")
        || transcript
            .parent()
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .is_none_or(|name| name != ".system_generated")
    {
        return Err(invalid());
    }
    let session = transcript
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .and_then(Path::file_name)
        .and_then(|s| s.to_str())
        .ok_or_else(invalid)?;

    // Phase 1 (read-only): check scan_enabled + cursor mtime/size fast-skip.
    let settings = super::source_settings::load_source_settings(
        ledger,
        scope,
        &source.target_host,
        &source.app,
    )
    .map_err(|_| UsageStoreError::StorageUnavailable)?;
    if !settings.settings.scan_enabled {
        return Err(UsageCursorError::ScanDisabled.into());
    }
    let old = load_usage_cursor(ledger, scope, source)?;
    let meta = std::fs::metadata(transcript).map_err(|_| AgyScanError::SourceUnavailable)?;
    if !meta.is_file() {
        return Err(AgyScanError::SourceUnavailable);
    }
    let file_size = meta.len();
    let modified_nanos = file_mtime_nanos(&meta);
    let current_companion = companion_state(transcript);
    if let Some(old_cursor) = &old
        && old_cursor.matches_file_stamp(file_size, modified_nanos)
        && old_cursor
            .parser_state
            .as_deref()
            .and_then(|raw| serde_json::from_str::<AgyCursorState>(raw).ok())
            .as_ref()
            == Some(&current_companion)
    {
        return Ok(AgyScanOutcome::default());
    }

    // Phase 2 (out-of-transaction I/O + parsing + companion DB read).
    let rows = app_session_native::agy::records(transcript)
        .map_err(|_| AgyScanError::SourceUnavailable)?;
    let steps: Vec<_> = rows
        .iter()
        .filter(|r| r["type"] == "PLANNER_RESPONSE" && r["status"] == "DONE")
        .filter_map(|r| r["step_index"].as_u64())
        .collect();
    let native = agy_native::generations_for_transcript(transcript, &steps)
        .map_err(|_| AgyScanError::SourceUnavailable)?;
    let mut current = None;
    let mut outcome = AgyScanOutcome::default();
    let mut pending = Vec::new();
    for row in &rows {
        if row["type"] == "USER_INPUT" {
            if let Some(model) = row["content"].as_str().and_then(selection) {
                current = Some(model);
            }
            continue;
        }
        if row["type"] != "PLANNER_RESPONSE" || row["status"] != "DONE" {
            continue;
        }
        let step = row["step_index"].as_u64().ok_or_else(invalid)?;
        let generation = native.get(&step);
        let native_model = generation.and_then(|g| g.model.clone());
        let explicit = row["model"].as_str().and_then(known);
        let estimated = native_model.is_none() && explicit.is_none() && current.is_some();
        let model = native_model.or(explicit).or_else(|| current.clone());
        let tokens = UsageTokens {
            input: row["input_tokens"].as_u64(),
            output: row["output_tokens"].as_u64(),
            cache_read: row["cache_read_tokens"].as_u64(),
            cache_creation: row["cache_write_tokens"].as_u64(),
            reasoning: row["reasoning_tokens"].as_u64(),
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
        let Some(timestamp) = app_session_native::agy::timestamp(row) else {
            outcome.deferred += 1;
            continue;
        };
        let mut pricing = None;
        if let Some(model) = &model {
            for candidate in super::model_names::model_pricing_candidates(&pricing_id(model)) {
                if let Some(price) = lookup_price(&candidate)? {
                    pricing = Some((candidate, price));
                    break;
                }
            }
        }
        let cost = calculate(&tokens, pricing.as_ref().map(|(_, p)| p), Some(Decimal::ONE))
            .map_err(|_| invalid())?;
        let priced = cost.is_some();
        let mut cost = cost
            .map(|c| c.to_usage_cost())
            .unwrap_or(UsageCost { source: UsageCostSource::Unknown, amount_usd: None });
        if estimated && priced {
            cost.source = UsageCostSource::Estimated;
        }
        let timing = generation.and_then(|g| g.timing);
        let identity = UsageSourceIdentity {
            target_host: source.target_host.clone(),
            app: source.app.clone(),
            instance_id: source.instance_id.clone(),
            file_identity: source.file_identity.clone(),
            kind: UsageSourceKind::Native,
            native_session_id: Some(session.to_owned()),
            native_request_id: step.to_string(),
        };
        let id = format!(
            "agy:{}",
            hex::encode(Sha256::digest(
                serde_json::to_vec(&(scope, &identity)).map_err(|_| invalid())?
            ))
        );
        let record = StoredUsageRecord {
            record: UsageRecord {
                id: id.clone(),
                started_at_unix_seconds: UsageUnixSeconds(timestamp / 1000),
                provider: UsageProvider::Unknown,
                sources: vec![UsageSourceRef {
                    source_id: id,
                    kind: UsageSourceKind::Native,
                    app: source.app.clone(),
                    native_session_id: Some(session.to_owned()),
                    native_request_id: Some(step.to_string()),
                }],
                models: UsageModels {
                    request_model: model.clone(),
                    response_model: model,
                    pricing_model: if priced { pricing.map(|(id, _)| id) } else { None },
                    pricing_multiplier: priced.then(|| "1".into()),
                    multiplier_basis: if estimated {
                        Some("estimated: Antigravity step Model Selection".into())
                    } else {
                        priced.then(|| "Antigravity generation pricing".into())
                    },
                },
                status: UsageRequestStatus::Succeeded,
                billable: true,
                tokens: Some(tokens),
                cost,
                performance: UsagePerformance {
                    first_token_ms: timing.map(|t| measured(t.first_token_ms)),
                    latency_ms: timing.map(|t| measured(t.latency_ms)),
                    output_tokens_per_second: None,
                },
                suspected_duplicate_of: None,
            },
            status_code: None,
            failure: None,
        };
        pending.push((identity, record, estimated));
    }

    // Short immediate write transaction.
    let tx = ledger.transaction_with_behavior(TransactionBehavior::Immediate).map_err(storage)?;
    let settings =
        super::source_settings::load_source_settings(&tx, scope, &source.target_host, &source.app)
            .map_err(|_| UsageStoreError::StorageUnavailable)?;
    if !settings.settings.scan_enabled {
        return Err(UsageCursorError::ScanDisabled.into());
    }
    for (identity, record, estimated) in &pending {
        match save_usage_record_in_transaction(&tx, scope, identity, record)? {
            UsageSaveOutcome::Inserted { .. } => outcome.imported += 1,
            UsageSaveOutcome::Replayed { .. } => outcome.replayed += 1,
        }
        if *estimated {
            outcome.estimated_models += 1;
        }
    }
    let cursor = UsageCursor {
        byte_offset: 0,
        line_offset: 0,
        tail_fingerprint: vec![0; 32],
        parser_state: Some(serde_json::to_string(&current_companion).map_err(|_| invalid())?),
        modified_nanos,
        file_size: Some(file_size),
    };
    save_usage_cursor_in_transaction(&tx, scope, source, &cursor)?;
    tx.commit().map_err(storage)?;
    if outcome.imported > 0 {
        notify_statistics_revision_changed();
    }
    Ok(outcome)
}
