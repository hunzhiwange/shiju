use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use super::{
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
use serde_json::Value;
use sha2::{Digest, Sha256};
use {vw_api_transport::id::ProjectScope, vw_api_usage::*};

const MAX_LINE_BYTES: usize = 8 * 1024 * 1024;
const SETTLE_SECONDS: i64 = 60;

fn invalid() -> UsageCursorError {
    UsageCursorError::InvalidRecord
}
fn storage(_: rusqlite::Error) -> UsageCursorError {
    UsageStoreError::StorageUnavailable.into()
}

pub fn collect_grokbuild_session_files(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    fn directory(path: &Path) -> std::io::Result<()> {
        let meta = fs::symlink_metadata(path)?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Invalid GrokBuild root",
            ));
        }
        Ok(())
    }
    fn walk(path: &Path, depth: usize, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() && depth < 16 {
                walk(&entry.path(), depth + 1, files)?;
            } else if kind.is_file() && entry.file_name() == "updates.jsonl" {
                files.push(entry.path());
            }
        }
        Ok(())
    }
    if !root.is_absolute() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Invalid GrokBuild root",
        ));
    }
    directory(root)?;
    let mut files = Vec::new();
    for name in ["sessions", "archived_sessions"] {
        let path = root.join(name);
        match directory(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            result => result?,
        }
        walk(&path, 0, &mut files)?;
    }
    files.sort();
    Ok(files)
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Counters {
    input: u64,
    output: u64,
    cached: u64,
    reasoning: u64,
    ticks: u64,
}
impl Counters {
    fn parse(value: &Value) -> Self {
        let n = |key| value.get(key).and_then(Value::as_u64).unwrap_or(0);
        Self {
            input: n("inputTokens"),
            output: n("outputTokens"),
            cached: n("cachedReadTokens"),
            reasoning: n("reasoningTokens"),
            ticks: n("costUsdTicks"),
        }
    }
    fn delta(&self, old: &Self) -> Self {
        Self {
            input: self.input.saturating_sub(old.input),
            output: self.output.saturating_sub(old.output),
            cached: self.cached.saturating_sub(old.cached),
            reasoning: self.reasoning.saturating_sub(old.reasoning),
            ticks: self.ticks.saturating_sub(old.ticks),
        }
    }
    fn advance(&mut self, current: &Self) {
        self.input = self.input.max(current.input);
        self.output = self.output.max(current.output);
        self.cached = self.cached.max(current.cached);
        self.reasoning = self.reasoning.max(current.reasoning);
        self.ticks = self.ticks.max(current.ticks);
    }
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    prompts: BTreeMap<String, Counters>,
}
#[derive(Debug, Default)]
pub struct GrokBuildScanOutcome {
    pub imported: usize,
    pub replayed: usize,
    pub deferred: bool,
    pub skipped_lines: usize,
    pub history_changed: bool,
}

fn line(reader: &mut impl BufRead) -> std::io::Result<(Vec<u8>, u64, bool)> {
    let mut bytes = Vec::new();
    let mut consumed = 0u64;
    let mut oversized = false;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok((bytes, consumed, false));
        }
        let end = available.iter().position(|b| *b == b'\n').map(|n| n + 1);
        let count = end.unwrap_or(available.len());
        consumed += count as u64;
        if consumed > MAX_LINE_BYTES as u64 {
            oversized = true;
            bytes.clear();
        }
        if !oversized {
            bytes.extend_from_slice(&available[..count]);
        }
        reader.consume(count);
        if end.is_some() {
            return Ok((bytes, consumed, true));
        }
    }
}
fn fingerprint(file: &mut File, end: u64) -> Result<Vec<u8>, UsageCursorError> {
    let count = end.min(4096);
    file.seek(SeekFrom::Start(end - count))?;
    let mut bytes = vec![0; count as usize];
    file.read_exact(&mut bytes)?;
    Ok(Sha256::digest(bytes).to_vec())
}

pub fn scan_grokbuild_file(
    connection: &mut Connection,
    scope: &ProjectScope,
    source: &UsageCursorKey,
    file: &mut File,
    now: i64,
    mut lookup_price: impl FnMut(&str) -> Result<Option<ModelPricing>, UsageCursorError>,
) -> Result<GrokBuildScanOutcome, UsageCursorError> {
    if source.app != "grokbuild" {
        return Err(invalid());
    }
    // Phase 1 (read-only): check scan_enabled + cursor mtime/size fast-skip.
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
        return Err(invalid());
    }
    let length = metadata.len();
    let modified_nanos = file_mtime_nanos(&metadata);
    if let Some(old_cursor) = &old
        && old_cursor.matches_file_stamp(length, modified_nanos)
    {
        return Ok(GrokBuildScanOutcome::default());
    }

    // Phase 2 (out-of-transaction I/O + parsing + pricing).
    let changed = match &old {
        Some(c) => {
            c.byte_offset > length || fingerprint(file, c.byte_offset)? != c.tail_fingerprint
        }
        None => false,
    };
    let mut cursor = old.clone().unwrap_or(UsageCursor {
        byte_offset: 0,
        line_offset: 0,
        tail_fingerprint: Vec::new(),
        parser_state: None,
        modified_nanos: None,
        file_size: None,
    });
    let mut state: State = cursor
        .parser_state
        .as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map_err(|_| UsageCursorError::InvalidCursor)?
        .unwrap_or_default();
    if changed {
        cursor.byte_offset = 0;
        cursor.line_offset = 0;
    }
    let mut result = GrokBuildScanOutcome { history_changed: changed, ..Default::default() };
    let mut pending = Vec::new();
    file.seek(SeekFrom::Start(cursor.byte_offset))?;
    {
        let mut reader = BufReader::new((&mut *file).take(length - cursor.byte_offset));
        loop {
            let (bytes, consumed, complete) = line(&mut reader)?;
            if !complete {
                break;
            }
            if !changed {
                let value = serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null);
                let update = &value["params"]["update"];
                if value["method"] == "_x.ai/session/update"
                    && update["sessionUpdate"] == "turn_completed"
                    && update["usage"].is_object()
                {
                    let timestamp = value["timestamp"]
                        .as_i64()
                        .or_else(|| {
                            value["timestamp"]
                                .as_str()
                                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                                .map(|t| t.timestamp())
                        })
                        .ok_or_else(invalid)?;
                    if now.saturating_sub(timestamp) < SETTLE_SECONDS {
                        result.deferred = true;
                        break;
                    }
                    let prompt = update["prompt_id"]
                        .as_str()
                        .filter(|s| !s.is_empty() && !s.contains('\0'))
                        .ok_or_else(invalid)?;
                    let usage = &update["usage"];
                    let models: Vec<(&str, &Value)> = usage["modelUsage"]
                        .as_object()
                        .filter(|m| !m.is_empty())
                        .map(|m| m.iter().map(|(k, v)| (k.as_str(), v)).collect())
                        .unwrap_or_else(|| vec![("unknown", usage)]);
                    for (model, value) in models {
                        let key = serde_json::to_string(&(prompt, model)).map_err(|_| invalid())?;
                        let current = Counters::parse(value);
                        let previous = state.prompts.entry(key).or_default();
                        let delta = current.delta(previous);
                        previous.advance(&current);
                        if delta.input == 0 && delta.output == 0 && delta.cached == 0 {
                            continue;
                        }
                        let tokens = UsageTokens {
                            input: Some(delta.input),
                            output: Some(delta.output),
                            cache_read: Some(delta.cached),
                            reasoning: Some(delta.reasoning),
                            cache_creation: None,
                            cache_creation_1h: None,
                            input_semantics: UsageInputSemantics::Total,
                            reasoning_semantics: UsageReasoningSemantics::IncludedInOutput,
                        };
                        let price = lookup_price(model)?;
                        let calculated = calculate(&tokens, price.as_ref(), Some(Decimal::ONE))
                            .map_err(|_| invalid())?;
                        let partial = usage["costIsPartial"].as_bool() == Some(true)
                            || value["costIsPartial"].as_bool() == Some(true);
                        let cost = if !partial && delta.ticks > 0 {
                            UsageCost {
                                source: UsageCostSource::Native,
                                amount_usd: Some(
                                    (Decimal::from(delta.ticks) / Decimal::from(10_000_000_000u64))
                                        .normalize()
                                        .to_string(),
                                ),
                            }
                        } else {
                            calculated.map(|c| c.to_usage_cost()).unwrap_or(UsageCost {
                                source: UsageCostSource::Unknown,
                                amount_usd: None,
                            })
                        };
                        let native_id = serde_json::to_string(&(prompt, model, &*previous))
                            .map_err(|_| invalid())?;
                        let identity = UsageSourceIdentity {
                            target_host: source.target_host.clone(),
                            app: source.app.clone(),
                            instance_id: source.instance_id.clone(),
                            file_identity: source.file_identity.clone(),
                            kind: UsageSourceKind::Native,
                            native_session_id: Some(source.file_identity.clone()),
                            native_request_id: native_id.clone(),
                        };
                        let id = format!(
                            "grok_session:{}",
                            hex::encode(Sha256::digest(
                                serde_json::to_vec(&(scope, &identity)).map_err(|_| invalid())?
                            ))
                        );
                        let priced = price.is_some() && cost.source == UsageCostSource::Calculated;
                        let record = StoredUsageRecord {
                            record: UsageRecord {
                                id: id.clone(),
                                started_at_unix_seconds: UsageUnixSeconds(timestamp),
                                provider: UsageProvider::Unknown,
                                sources: vec![UsageSourceRef {
                                    source_id: id,
                                    kind: UsageSourceKind::Native,
                                    app: source.app.clone(),
                                    native_session_id: Some(source.file_identity.clone()),
                                    native_request_id: Some(native_id),
                                }],
                                models: UsageModels {
                                    request_model: Some(model.into()),
                                    response_model: Some(model.into()),
                                    pricing_model: priced.then(|| model.into()),
                                    pricing_multiplier: priced.then(|| "1".into()),
                                    multiplier_basis: priced
                                        .then(|| "native GrokBuild turn pricing".into()),
                                },
                                status: UsageRequestStatus::Unknown,
                                billable: true,
                                tokens: Some(tokens),
                                cost,
                                performance: UsagePerformance {
                                    first_token_ms: None,
                                    latency_ms: None,
                                    output_tokens_per_second: None,
                                },
                                suspected_duplicate_of: None,
                            },
                            status_code: None,
                            failure: None,
                        };
                        pending.push((identity, record));
                    }
                } else if bytes.is_empty() || value.is_null() {
                    result.skipped_lines += 1;
                }
            }
            cursor.byte_offset += consumed;
            cursor.line_offset += 1;
        }
    }
    let after_meta = file.metadata()?;
    if after_meta.len() != length || after_meta.modified()? != metadata.modified()? {
        return Err(UsageCursorError::SourceChangedDuringScan);
    }
    if !changed
        && let Some(old_cursor) = &old
        && fingerprint(file, old_cursor.byte_offset)? != old_cursor.tail_fingerprint
    {
        return Err(UsageCursorError::SourceChangedDuringScan);
    }
    cursor.tail_fingerprint = fingerprint(file, cursor.byte_offset)?;
    cursor.parser_state = Some(serde_json::to_string(&state).map_err(|_| invalid())?);
    if result.deferred {
        cursor.file_size = None;
        cursor.modified_nanos = None;
    } else {
        cursor.file_size = Some(length);
        cursor.modified_nanos = modified_nanos;
    }
    if !changed && pending.is_empty() && old.as_ref() == Some(&cursor) {
        return Ok(result);
    }

    // Short immediate write transaction.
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
    for (identity, record) in &pending {
        match save_usage_record_in_transaction(&transaction, scope, identity, record)? {
            UsageSaveOutcome::Inserted { .. } => result.imported += 1,
            UsageSaveOutcome::Replayed { .. } => result.replayed += 1,
        }
    }
    save_usage_cursor_in_transaction(&transaction, scope, source, &cursor)?;
    transaction.commit().map_err(storage)?;
    if result.imported > 0 {
        notify_statistics_revision_changed();
    }
    Ok(result)
}
