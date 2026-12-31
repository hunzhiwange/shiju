use std::{str::FromStr, time::Instant};
use vw_api_usage::{UsageCostSource, UsageProvider};

use rusqlite::{Connection, params};
use rust_decimal::Decimal;

use vw_api_apps_usage::apps_usage::{UsageCredentialState, UsageQueryData, UsageQueryOutcome};

use super::{
    cache::{UsageCache, UsageCacheKey, UsageCacheResult},
    store::{StoredUsageRecord, UsageStoreError},
};

pub use app_usage_core::limits::{LedgerLimitPeriod, LimitState, LimitWindow, ProviderLimitStatus};
use app_usage_core::limits::{combine, quota_window, total_tokens};

pub fn check_provider_limits(
    connection: &Connection,
    cache: &UsageCache,
    key: &UsageCacheKey,
    periods: &[LedgerLimitPeriod],
    now: i64,
    monotonic_now: Instant,
) -> Result<ProviderLimitStatus, UsageStoreError> {
    if periods.iter().any(|p| {
        p.start_unix_seconds > now
            || p.reset_unix_seconds <= now
            || p.usd.is_some_and(|v| v < Decimal::ZERO)
    }) {
        return Err(UsageStoreError::InvalidInput);
    }
    let mut windows = Vec::new();
    let quota_state = match cache.snapshot(key, monotonic_now) {
        Some(UsageCacheResult::Current(result))
            if result.credential_state == UsageCredentialState::Valid =>
        {
            let fresh = result.queried_at.is_some_and(|at| {
                now.checked_mul(1000)
                    .and_then(|now| now.checked_sub(at.0))
                    .is_some_and(|age| (0..60_000).contains(&age))
            });
            match result.outcome {
                UsageQueryOutcome::Success { data } if fresh => {
                    match data {
                        UsageQueryData::OfficialSubscription(data) => {
                            windows.extend(data.windows.iter().map(|w| quota_window(w, now)))
                        }
                        UsageQueryData::CodingPlan(data) => {
                            windows.extend(data.iter().map(|w| quota_window(w, now)))
                        }
                        _ => {}
                    }
                    combine(windows.iter().map(|w| w.state))
                }
                UsageQueryOutcome::Failure { .. } => LimitState::Failed,
                _ => LimitState::Unknown,
            }
        }
        Some(UsageCacheResult::Stale { .. }) | Some(UsageCacheResult::Current(_)) => {
            LimitState::Failed
        }
        None => LimitState::Unknown,
    };
    let Some(min_start) = periods.iter().map(|p| p.start_unix_seconds).min() else {
        return Ok(ProviderLimitStatus {
            provider_id: key.provider.clone(),
            state: combine(windows.iter().map(|w| w.state).chain(std::iter::once(quota_state))),
            windows,
        });
    };
    let scope = serde_json::to_string(&(&key.project, &key.host))
        .map_err(|_| UsageStoreError::InvalidInput)?;
    let app = serde_json::to_value(key.app).map_err(|_| UsageStoreError::InvalidInput)?;
    let app = app.as_str().ok_or(UsageStoreError::InvalidInput)?;
    let mut statement = connection
        .prepare_cached(
            "SELECT payload_json FROM usage_records
             WHERE scope_key = ?1
               AND provider_id = ?2
               AND billable = 1
               AND (app = ?3 OR app IS NULL)
               AND started_at >= ?4
               AND started_at <= ?5",
        )
        .map_err(|_| UsageStoreError::StorageUnavailable)?;
    let rows = statement
        .query_map(params![scope, key.provider, app, min_start, now], |row| row.get::<_, String>(0))
        .map_err(|_| UsageStoreError::StorageUnavailable)?;
    let mut records = Vec::new();
    for row in rows {
        let record: StoredUsageRecord =
            serde_json::from_str(&row.map_err(|_| UsageStoreError::StorageUnavailable)?)
                .map_err(|_| UsageStoreError::StorageUnavailable)?;
        if matches!(&record.record.provider, UsageProvider::Known { provider_id } if provider_id == &key.provider)
            && record.record.sources.iter().any(|s| s.app == app)
            && record.record.billable
        {
            records.push(record.record);
        }
    }
    let rollup_filter = vw_api_usage::UsageFilter {
        app: Some(app.to_owned()),
        provider: Some(UsageProvider::Known { provider_id: key.provider.clone() }),
        billable: Some(true),
        ..Default::default()
    };
    let archived = super::retention::load_daily_rollups_filtered(
        connection,
        &key.project,
        &key.host,
        Some(min_start),
        now,
        true,
        &rollup_filter,
    )
    .map_err(|_| UsageStoreError::StorageUnavailable)?;
    for period in periods {
        let mut usd = Some(Decimal::ZERO);
        let mut tokens = Some(0_u64);
        for record in records.iter().filter(|r| {
            r.started_at_unix_seconds.0 >= period.start_unix_seconds
                && r.started_at_unix_seconds.0 <= now
        }) {
            let cost = match record.cost.source {
                UsageCostSource::Native | UsageCostSource::Calculated => record
                    .cost
                    .amount_usd
                    .as_deref()
                    .and_then(|s| Decimal::from_str(s).ok())
                    .filter(|v| *v >= Decimal::ZERO),
                _ => None,
            };
            usd = usd.zip(cost).and_then(|(sum, v)| sum.checked_add(v));
            tokens = tokens
                .zip(record.tokens.as_ref().and_then(total_tokens))
                .and_then(|(sum, v)| sum.checked_add(v));
        }
        for rollup in archived.iter().filter(|r| {
            r.dimensions.billable
                && matches!(&r.dimensions.provider, UsageProvider::Known { provider_id } if provider_id == &key.provider)
                && r.dimensions.sources.iter().any(|source| source.app == app)
        }) {
            let day = rollup.dimensions.day_unix_seconds;
            let end = day.checked_add(86400).ok_or(UsageStoreError::StorageUnavailable)?;
            if end <= period.start_unix_seconds || day > now { continue; }
            if day < period.start_unix_seconds || end.saturating_sub(1) > now {
                usd = None;
                tokens = None;
                continue;
            }
            let cost = if rollup.unknown_cost_requests == 0 && matches!(
                rollup.dimensions.cost_source, UsageCostSource::Native | UsageCostSource::Calculated
            ) {
                Decimal::from_str(&rollup.known_cost_usd).ok()
            } else { None };
            usd = usd.zip(cost).and_then(|(sum, value)| sum.checked_add(value));
            tokens = tokens.zip(rollup.tokens.as_ref().and_then(total_tokens))
                .and_then(|(sum, value)| sum.checked_add(value));
        }
        for (unit, used, limit) in [
            ("USD", usd, period.usd),
            ("tokens", tokens.map(Decimal::from), period.tokens.map(Decimal::from)),
        ] {
            if let Some(limit) = limit {
                windows.push(LimitWindow {
                    name: period.name.clone(),
                    unit: unit.into(),
                    used: used.map(|v| v.to_string()),
                    limit: Some(limit.to_string()),
                    resets_at: chrono::DateTime::from_timestamp(period.reset_unix_seconds, 0)
                        .map(|v| v.to_rfc3339()),
                    state: match used {
                        Some(used) if used >= limit => LimitState::Exhausted,
                        Some(_) => LimitState::Available,
                        None => LimitState::Unknown,
                    },
                });
            }
        }
    }
    Ok(ProviderLimitStatus {
        provider_id: key.provider.clone(),
        state: combine(windows.iter().map(|w| w.state).chain(std::iter::once(quota_state))),
        windows,
    })
}
