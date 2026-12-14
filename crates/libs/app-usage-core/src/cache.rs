use std::sync::Arc;
use vw_api_apps_usage::apps_usage::UsageQueryResult;

#[derive(Debug, PartialEq)]
pub enum UsageCacheResult {
    Current(UsageQueryResult),
    Stale {
        last_success: Arc<UsageQueryResult>,
        failure: UsageQueryResult,
    },
}
