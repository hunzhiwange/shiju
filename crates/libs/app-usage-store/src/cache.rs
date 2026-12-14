use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use {
    vw_api_app_identity::AppId,
    vw_api_app_auth::AuthService,
    vw_api_apps_usage::apps_usage::UsageCredentialState,
    vw_api_apps_usage::apps_usage::UsageQueryErrorCode,
    vw_api_apps_usage::apps_usage::UsageQueryKind,
    vw_api_apps_usage::apps_usage::UsageQueryOutcome,
    vw_api_apps_usage::apps_usage::UsageQueryResult,
    vw_api_transport::id::ProjectScope,
};

use super::binding::UsageAccount;

const SUCCESS_TTL: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct UsageCacheKey {
    pub project: ProjectScope,
    pub principal: String,
    pub host: String,
    pub app: AppId,
    pub provider: String,
    pub kind: UsageQueryKind,
    pub account: Option<(AuthService, UsageAccount)>,
    pub credential_version: u64,
    pub configuration_version: u64,
}

pub use app_usage_core::cache::UsageCacheResult;

#[derive(Default)]
pub struct UsageCache {
    last_successes: HashMap<UsageCacheKey, (Instant, Arc<UsageQueryResult>)>,
    latest: HashMap<UsageCacheKey, Arc<UsageQueryResult>>,
}

impl UsageCache {
    pub fn record(
        &mut self,
        key: &UsageCacheKey,
        result: UsageQueryResult,
        now: Instant,
    ) -> UsageCacheResult {
        use UsageQueryErrorCode::{Timeout, Transport, UpstreamRateLimited, UpstreamUnavailable};

        let latest = Arc::new(result.clone());
        self.latest.insert(key.clone(), Arc::clone(&latest));
        match (&result.credential_state, &result.outcome) {
            (UsageCredentialState::Valid, UsageQueryOutcome::Success { .. })
                if result.queried_at.is_some() =>
            {
                self.last_successes
                    .retain(|_, (at, _)| now.saturating_duration_since(*at) < SUCCESS_TTL);
                self.last_successes.insert(key.clone(), (now, latest));
            }
            (UsageCredentialState::Valid, UsageQueryOutcome::Failure { error, .. })
                if matches!(
                    error.code,
                    Timeout | Transport | UpstreamRateLimited | UpstreamUnavailable
                ) =>
            {
                if let Some((at, last_success)) = self.last_successes.get(key)
                    && now.checked_duration_since(*at).is_some_and(|age| age < SUCCESS_TTL)
                {
                    return UsageCacheResult::Stale {
                        last_success: last_success.clone(),
                        failure: result,
                    };
                }
                self.last_successes.remove(key);
            }
            _ => {
                self.last_successes.remove(key);
            }
        }
        UsageCacheResult::Current(result)
    }

    pub fn snapshot(&self, key: &UsageCacheKey, now: Instant) -> Option<UsageCacheResult> {
        let latest = self.latest.get(key)?;
        if matches!(latest.outcome, UsageQueryOutcome::Failure { .. })
            && let Some((at, success)) = self.last_successes.get(key)
            && now.checked_duration_since(*at).is_some_and(|age| age < SUCCESS_TTL)
        {
            return Some(UsageCacheResult::Stale {
                last_success: Arc::clone(success),
                failure: latest.as_ref().clone(),
            });
        }
        Some(UsageCacheResult::Current(latest.as_ref().clone()))
    }

    pub fn invalidate(&mut self, key: &UsageCacheKey) {
        self.last_successes.remove(key);
        self.latest.remove(key);
    }
}
