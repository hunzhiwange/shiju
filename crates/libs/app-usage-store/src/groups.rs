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
    retention::{UsageRollupDimensions, load_daily_rollups_filtered},
    store::{StoredUsageRecord, append_usage_record_filter_sql},
};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MetricSamples {
    pub samples: u64,
    pub mean: Option<f64>,
}

impl MetricSamples {
    fn add(&mut self, value: f64) -> Result<(), String> {
        if !value.is_finite() || value < 0.0 {
            return Err("invalid usage performance measurement".into());
        }
        self.samples = add(self.samples, 1)?;
        let previous = self.mean.unwrap_or(0.0);
        self.mean = Some(previous + (value - previous) / self.samples as f64);
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PerformanceStats {
    #[serde(default)]
    pub first_token_median_ms: Option<f64>,
    #[serde(default)]
    pub first_token_samples: u64,
    #[serde(default)]
    pub speed_output_tokens: u64,
    #[serde(default)]
    pub speed_duration_ms: f64,
    #[serde(default)]
    pub speed_samples: u64,

    #[serde(skip)]
    first_token_values: Vec<f64>,
    pub first_token_ms: MetricSamples,
    pub latency_ms: MetricSamples,
    pub output_tokens_per_second: MetricSamples,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenStats {
    pub requests: u64,
    pub tokens: UsageTokens,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostStats {
    pub source: UsageCostSource,
    pub requests: u64,
    pub amount_usd: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupStats {
    pub counts: UsageRequestCounts,
    pub succeeded: u64,
    pub failed: u64,
    pub cancelled: u64,
    pub unknown_status: u64,
    pub success_rate: Option<f64>,
    pub tokens: Vec<TokenStats>,
    pub costs: Vec<CostStats>,
    pub measured: PerformanceStats,
    pub estimated: PerformanceStats,
}

impl Default for GroupStats {
    fn default() -> Self {
        Self {
            counts: UsageRequestCounts {
                total_requests: 0,
                billable_requests: 0,
                unknown_cost_requests: 0,
            },
            succeeded: 0,
            failed: 0,
            cancelled: 0,
            unknown_status: 0,
            success_rate: None,
            tokens: Vec::new(),
            costs: Vec::new(),
            measured: PerformanceStats::default(),
            estimated: PerformanceStats::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderStats {
    pub app: Option<String>,
    #[serde(default)]
    pub session_logs_only: bool,
    pub provider: UsageProvider,
    pub stats: GroupStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelStats {
    pub model: Option<String>,
    pub stats: GroupStats,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum ProviderKey {
    Unknown,
    Known(String),
}

impl From<&UsageProvider> for ProviderKey {
    fn from(value: &UsageProvider) -> Self {
        match value {
            UsageProvider::Unknown => Self::Unknown,
            UsageProvider::Known { provider_id } => Self::Known(provider_id.clone()),
        }
    }
}

impl From<ProviderKey> for UsageProvider {
    fn from(value: ProviderKey) -> Self {
        match value {
            ProviderKey::Unknown => Self::Unknown,
            ProviderKey::Known(provider_id) => Self::Known { provider_id },
        }
    }
}

struct CostAccumulator {
    source: UsageCostSource,
    requests: u64,
    amount: Decimal,
}

#[derive(Default)]
struct GroupAccumulator {
    stats: GroupStats,
    costs: Vec<CostAccumulator>,
    has_non_native_source: bool,
}

impl GroupAccumulator {
    fn finalize(mut self) -> (GroupStats, bool) {
        self.stats.costs = self
            .costs
            .into_iter()
            .map(|cost| CostStats {
                source: cost.source,
                requests: cost.requests,
                amount_usd: cost.amount.normalize().to_string(),
            })
            .collect();
        for performance in [&mut self.stats.measured, &mut self.stats.estimated] {
            let values = &mut performance.first_token_values;
            values.sort_by(f64::total_cmp);
            let n = values.len();
            performance.first_token_median_ms = if n == 0 {
                None
            } else if n % 2 == 0 {
                Some(values[n / 2 - 1] / 2.0 + values[n / 2] / 2.0)
            } else {
                Some(values[n / 2])
            };
            values.clear();
        }
        (self.stats, self.has_non_native_source)
    }
}

pub fn get_provider_stats(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    range: &UsageResolvedRange,
    filter: &UsageFilter,
) -> Result<Vec<ProviderStats>, String> {
    let mut groups: BTreeMap<(Option<String>, ProviderKey), GroupAccumulator> = BTreeMap::new();
    visit_grouped(connection, scope, host, range, filter, |record, count, unknown_costs| {
        let apps: BTreeSet<_> = record
            .sources
            .iter()
            .filter(|s| filter.app.as_ref().is_none_or(|app| app == &s.app))
            .map(|s| Some(&s.app))
            .collect();
        let apps = if apps.is_empty() { BTreeSet::from([None]) } else { apps };
        let provider_key = ProviderKey::from(&record.provider);
        for app in apps {
            let session_logs_only = app.is_some_and(|app| {
                record
                    .sources
                    .iter()
                    .filter(|source| &source.app == app)
                    .all(|source| source.kind == UsageSourceKind::Native)
            });
            let group = groups.entry((app.cloned(), provider_key.clone())).or_default();
            group.has_non_native_source |= !session_logs_only;
            accumulate_group(group, record, count, unknown_costs)?;
        }
        Ok(())
    })?;
    Ok(groups
        .into_iter()
        .map(|((app, provider), group)| {
            let (stats, has_non_native_source) = group.finalize();
            ProviderStats {
                app,
                provider: provider.into(),
                session_logs_only: !has_non_native_source,
                stats,
            }
        })
        .collect())
}

pub fn get_model_stats(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    range: &UsageResolvedRange,
    filter: &UsageFilter,
) -> Result<Vec<ModelStats>, String> {
    let mut groups: BTreeMap<Option<String>, GroupAccumulator> = BTreeMap::new();
    visit_grouped(connection, scope, host, range, filter, |record, count, unknown_costs| {
        let model = [
            &record.models.pricing_model,
            &record.models.response_model,
            &record.models.request_model,
        ]
        .into_iter()
        .find_map(|v| v.as_ref().filter(|s| !s.is_empty()))
        .cloned();
        let group = groups.entry(model).or_default();
        accumulate_group(group, record, count, unknown_costs)
    })?;
    Ok(groups
        .into_iter()
        .map(|(model, group)| {
            let (stats, _) = group.finalize();
            ModelStats { model, stats }
        })
        .collect())
}

fn add(a: u64, b: u64) -> Result<u64, String> {
    a.checked_add(b).ok_or_else(|| "usage count overflow".into())
}

fn source_matches(source: &UsageSourceRef, f: &UsageFilter) -> bool {
    f.app.as_ref().is_none_or(|v| v == &source.app)
        && f.source_kind.is_none_or(|v| v == source.kind)
        && f.native_session_id.as_ref().is_none_or(|v| Some(v) == source.native_session_id.as_ref())
}

fn matches_filter(record: &UsageRecord, f: &UsageFilter) -> bool {
    f.provider.as_ref().is_none_or(|v| v == &record.provider)
        && f.request_model.as_ref().is_none_or(|v| Some(v) == record.models.request_model.as_ref())
        && f.response_model
            .as_ref()
            .is_none_or(|v| Some(v) == record.models.response_model.as_ref())
        && f.pricing_model.as_ref().is_none_or(|v| Some(v) == record.models.pricing_model.as_ref())
        && f.status.is_none_or(|v| v == record.status)
        && f.billable.is_none_or(|v| v == record.billable)
        && ((f.app.is_none() && f.source_kind.is_none() && f.native_session_id.is_none())
            || record.sources.iter().any(|source| source_matches(source, f)))
}

fn rollup_in_range(d: &UsageRollupDimensions, r: &UsageResolvedRange) -> Result<bool, String> {
    let start = r.start_unix_seconds.map(|v| v.0);
    let end = r.end_unix_seconds.0;
    if let Some(at) = d.started_at_unix_seconds {
        return Ok(start.is_none_or(|s| at >= s) && at < end);
    }
    let day = d.day_unix_seconds;
    let next = day.checked_add(86400).ok_or("usage day overflow")?;
    if start.is_some_and(|s| s >= next) || end <= day {
        return Ok(false);
    }
    if start.is_some_and(|s| s > day) || end < next {
        return Err("archive precision unavailable".into());
    }
    Ok(true)
}

fn visit_grouped(
    connection: &Connection,
    scope: &ProjectScope,
    host: &str,
    range: &UsageResolvedRange,
    filter: &UsageFilter,
    mut visit: impl FnMut(&UsageRecord, u64, Option<u64>) -> Result<(), String>,
) -> Result<(), String> {
    if host.trim().is_empty()
        || host.contains('\0')
        || range.start_unix_seconds.is_some_and(|s| s.0 > range.end_unix_seconds.0)
    {
        return Err("invalid usage group scope or range".into());
    }
    if range.start_unix_seconds.is_some_and(|s| s.0 == range.end_unix_seconds.0) {
        return Ok(());
    }
    let snapshot = connection.unchecked_transaction().map_err(|_| "usage snapshot unavailable")?;
    let key = serde_json::to_string(&(scope, host)).map_err(|_| "invalid usage scope")?;
    {
        let mut sql = String::from("SELECT payload_json FROM usage_records WHERE scope_key = ?");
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
        let mut statement =
            snapshot.prepare_cached(&sql).map_err(|_| "usage storage unavailable")?;
        let mut rows = statement
            .query(params_from_iter(params.iter()))
            .map_err(|_| "usage storage unavailable")?;
        while let Some(row) = rows.next().map_err(|_| "usage storage unavailable")? {
            let payload = row
                .get_ref(0)
                .map_err(|_| "usage storage unavailable")?
                .as_str()
                .map_err(|_| "usage storage unavailable")?;
            let stored: StoredUsageRecord =
                serde_json::from_str(payload).map_err(|_| "invalid stored usage record")?;
            let t = stored.record.started_at_unix_seconds.0;
            if t < range.end_unix_seconds.0
                && range.start_unix_seconds.is_none_or(|start| t >= start.0)
                && matches_filter(&stored.record, filter)
            {
                visit(&stored.record, 1, None)?;
            }
        }
    }
    for rollup in load_daily_rollups_filtered(
        &snapshot,
        scope,
        host,
        range.start_unix_seconds.map(|v| v.0),
        range.end_unix_seconds.0,
        false,
        filter,
    )
    .map_err(|_| "usage rollups unavailable")?
    {
        let d = rollup.dimensions;
        let timestamp = d.started_at_unix_seconds.unwrap_or(d.day_unix_seconds);
        let in_range = rollup_in_range(&d, range)?;
        if !in_range {
            continue;
        }
        let record = UsageRecord {
            id: String::new(),
            started_at_unix_seconds: UsageUnixSeconds(timestamp),
            provider: d.provider,
            sources: d.sources,
            models: d.models,
            status: d.status,
            billable: d.billable,
            tokens: rollup.tokens,
            cost: UsageCost {
                source: d.cost_source,
                amount_usd: (d.cost_source != UsageCostSource::Unknown)
                    .then_some(rollup.known_cost_usd),
            },
            performance: UsagePerformance {
                first_token_ms: None,
                latency_ms: None,
                output_tokens_per_second: None,
            },
            suspected_duplicate_of: None,
        };
        if matches_filter(&record, filter) {
            visit(&record, rollup.request_count, Some(rollup.unknown_cost_requests))?;
        }
    }
    Ok(())
}

fn accumulate_group(
    group: &mut GroupAccumulator,
    r: &UsageRecord,
    count: u64,
    unknown_costs: Option<u64>,
) -> Result<(), String> {
    let stats = &mut group.stats;
    stats.counts.total_requests = add(stats.counts.total_requests, count)?;
    if r.billable {
        stats.counts.billable_requests = add(stats.counts.billable_requests, count)?;
    }
    let status = match r.status {
        UsageRequestStatus::Succeeded => &mut stats.succeeded,
        UsageRequestStatus::Failed => &mut stats.failed,
        UsageRequestStatus::Cancelled => &mut stats.cancelled,
        UsageRequestStatus::Unknown => &mut stats.unknown_status,
    };
    *status = add(*status, count)?;
    let known = stats.counts.total_requests - stats.unknown_status;
    stats.success_rate = (known > 0).then(|| stats.succeeded as f64 / known as f64);
    let unknown =
        unknown_costs.unwrap_or(if r.cost.source == UsageCostSource::Unknown { count } else { 0 });
    if unknown > count {
        return Err("invalid unknown cost count".into());
    }
    stats.counts.unknown_cost_requests = add(stats.counts.unknown_cost_requests, unknown)?;
    if r.cost.source != UsageCostSource::Unknown {
        let amount = Decimal::from_str(r.cost.amount_usd.as_deref().ok_or("missing usage cost")?)
            .map_err(|_| "invalid usage cost")?;
        if amount < Decimal::ZERO {
            return Err("negative usage cost".into());
        }
        let index =
            group.costs.iter().position(|v| v.source == r.cost.source).unwrap_or_else(|| {
                group.costs.push(CostAccumulator {
                    source: r.cost.source,
                    requests: 0,
                    amount: Decimal::ZERO,
                });
                group.costs.len() - 1
            });
        let cost = &mut group.costs[index];
        cost.requests = add(cost.requests, count - unknown)?;
        cost.amount = cost.amount.checked_add(amount).ok_or("usage cost overflow")?;
    } else if r.cost.amount_usd.is_some() {
        return Err("unknown cost has an amount".into());
    }
    if let Some(tokens) = &r.tokens {
        let same_shape = |v: &TokenStats| {
            let a = &v.tokens;
            a.input_semantics == tokens.input_semantics
                && a.reasoning_semantics == tokens.reasoning_semantics
                && [
                    a.input,
                    a.output,
                    a.reasoning,
                    a.cache_read,
                    a.cache_creation,
                    a.cache_creation_1h,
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
        if let Some(bucket) = stats.tokens.iter_mut().find(|v| same_shape(v)) {
            bucket.requests = add(bucket.requests, count)?;
            for (sum, value) in [
                (&mut bucket.tokens.input, tokens.input),
                (&mut bucket.tokens.output, tokens.output),
                (&mut bucket.tokens.reasoning, tokens.reasoning),
                (&mut bucket.tokens.cache_read, tokens.cache_read),
                (&mut bucket.tokens.cache_creation, tokens.cache_creation),
                (&mut bucket.tokens.cache_creation_1h, tokens.cache_creation_1h),
            ] {
                if let (Some(a), Some(b)) = (*sum, value) {
                    *sum = Some(add(a, b)?);
                }
            }
        } else {
            stats.tokens.push(TokenStats { requests: count, tokens: tokens.clone() });
        }
    }
    let relay = r.sources.iter().any(|s| s.kind == UsageSourceKind::Relay);
    let expected =
        if relay { UsageMeasurementKind::Measured } else { UsageMeasurementKind::Estimated };
    let valid = |m: &Option<UsageMeasurement>| {
        m.as_ref()
            .filter(|m| m.kind == expected && m.value.is_finite() && m.value >= 0.0)
            .map(|m| m.value)
    };
    let first = valid(&r.performance.first_token_ms);
    let latency = valid(&r.performance.latency_ms);
    let performance = if relay { &mut stats.measured } else { &mut stats.estimated };
    if (!relay || r.status == UsageRequestStatus::Succeeded)
        && let Some(first) = first
    {
        performance.first_token_values.push(first);
        performance.first_token_samples = add(performance.first_token_samples, 1)?;
    }
    if let (Some(output), Some(latency)) = (r.tokens.as_ref().and_then(|t| t.output), latency) {
        let duration = if relay { first.map(|first| latency - first) } else { Some(latency) };
        let minimum_output = if relay { 100 } else { 200 };
        let minimum_duration = if relay { 100.0 } else { 1000.0 };
        if let Some(duration) = duration.filter(|d| *d >= minimum_duration)
            && output >= minimum_output
        {
            performance.speed_output_tokens = add(performance.speed_output_tokens, output)?;
            performance.speed_duration_ms += duration;
            if !performance.speed_duration_ms.is_finite() {
                return Err("usage duration overflow".into());
            }
            performance.speed_samples = add(performance.speed_samples, 1)?;
        }
    }
    for (index, measurement) in [
        &r.performance.first_token_ms,
        &r.performance.latency_ms,
        &r.performance.output_tokens_per_second,
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(m) = measurement {
            let performance = match m.kind {
                UsageMeasurementKind::Measured => &mut stats.measured,
                UsageMeasurementKind::Estimated => &mut stats.estimated,
            };
            match index {
                0 => &mut performance.first_token_ms,
                1 => &mut performance.latency_ms,
                _ => &mut performance.output_tokens_per_second,
            }
            .add(m.value)?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "usage_replica_05_tests.rs"]
mod usage_replica_05_tests;
