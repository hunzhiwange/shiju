use std::collections::{HashMap, HashSet};

use {
    vw_gateway_client::GatewayClient,
    vw_api_app_identity::AppId,
    vw_api_app_auth::AuthErrorCode,
    vw_api_apps_usage::apps_usage::UsageSnapshotQuery,
    vw_api_apps_usage::apps_usage::UsageSnapshotResponse,
    vw_api_transport::id::ProjectId,
};

#[cfg(not(target_arch = "wasm32"))]
use crate::refresh::{read_snapshot, refresh_one};
#[path = "apps_usage_cards/view.rs"]
mod view;
pub use view::provider_view;
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Provider(AppId, String),
}

#[derive(Clone, Debug)]
pub enum Event {
    Read(Target),
    Refresh(Target, String),
    ToggleDetails(Target, String),
    Finished(Target, Scope, u64, CardResult),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    pub endpoint: crate::Identity,
    pub project: ProjectId,
    pub host: String,
    pub provider_generation: u64,
    pub catalog_generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Denied,
    Unsupported,
    Changed,
    Reauth,
    Unavailable,
    InvalidResponse,
    RefreshFailed,
}

impl Failure {
    pub fn label(self) -> &'static str {
        match self {
            Self::Denied => "当前连接没有额度权限",
            Self::Unsupported => "当前环境暂不支持此额度查询",
            Self::Changed => "供应商或绑定账号已变化，请重新读取",
            Self::Reauth => "账号需要重新授权",
            Self::Unavailable => "额度服务暂不可用",
            Self::InvalidResponse => "网关返回了无效的额度响应",
            Self::RefreshFailed => "额度刷新未完成，请重试",
        }
    }

    pub fn gateway(status: u16, code: Option<AuthErrorCode>) -> Self {
        match (status, code) {
            (_, Some(AuthErrorCode::ReauthRequired)) => Self::Reauth,
            (401 | 403, _) => Self::Denied,
            (404 | 409, _) => Self::Changed,
            (501, _) => Self::Unsupported,
            _ => Self::Unavailable,
        }
    }
}

pub type CardResult = Result<Vec<CardSnapshot>, Failure>;

#[derive(Clone, Debug)]
pub struct CardSnapshot {
    pub selection: UsageSnapshotQuery,
    pub snapshot: Result<UsageSnapshotResponse, Failure>,
    pub refresh_failure: Option<Failure>,
}

impl CardSnapshot {
    pub fn new(
        mut selection: UsageSnapshotQuery,
        snapshot: Result<UsageSnapshotResponse, Failure>,
        refresh_failure: Option<Failure>,
    ) -> Self {
        if selection.kind.is_none()
            && let Ok(response) = &snapshot
            && let [kind] = response.capabilities.as_slice()
        {
            selection.kind = Some(*kind);
        }
        Self { selection, snapshot, refresh_failure }
    }

    pub fn provider(&self) -> &str {
        &self.selection.provider_id
    }
}

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub pending: Option<u64>,
    pub refreshing: Option<String>,
    pub result: Option<CardResult>,
    expanded: HashSet<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Cards {
    pub scope: Option<Scope>,
    pub entries: HashMap<Target, Entry>,
    sequence: u64,
}

impl Cards {
    pub fn toggle_details(&mut self, scope: &Scope, target: &Target, provider: String) {
        if self.scope.as_ref() == Some(scope)
            && let Some(entry) = self.entries.get_mut(target)
            && matches!(&entry.result, Some(Ok(items)) if has_snapshot(items, &provider))
            && !entry.expanded.remove(&provider) { entry.expanded.insert(provider); }
    }
    pub fn clear(&mut self) {
        self.scope = None;
        self.entries.clear();
    }

    pub fn refreshing(&self, scope: &Scope) -> bool {
        self.scope.as_ref() == Some(scope)
            && self.entries.values().any(|entry| entry.refreshing.is_some())
    }

    fn next_ticket(&mut self) -> u64 {
        self.sequence = self.sequence.wrapping_add(1);
        self.sequence
    }

    pub fn begin(&mut self, target: Target) -> u64 {
        let ticket = self.next_ticket();
        let entry = self.entries.entry(target).or_default();
        entry.pending = Some(ticket);
        ticket
    }

    pub fn finish(&mut self, target: &Target, ticket: u64, result: CardResult) -> bool {
        let Some(entry) = self.entries.get_mut(target) else { return false };
        if entry.pending != Some(ticket) {
            return false;
        }
        entry.pending = None;
        entry.refreshing = None;
        entry
            .expanded
            .retain(|provider| result.as_ref().is_ok_and(|items| has_snapshot(items, provider)));
        entry.result = Some(result);
        true
    }
}

pub fn has_snapshot(result: &[CardSnapshot], provider: &str) -> bool {
    result.iter().any(|entry| {
        entry.provider() == provider
            && entry.snapshot.as_ref().is_ok_and(|response| response.snapshot.is_some())
    })
}

pub struct QueryContext {
    pub project: ProjectId,
    pub host: String,
    pub token: String,
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn read(
    client: &GatewayClient,
    context: &QueryContext,
    target: &Target,
    refresh: Option<&str>,
) -> CardResult {
    let Target::Provider(app, provider) = target;
    if refresh.is_some_and(|id| id != provider.as_str()) {
        return Err(Failure::Changed);
    }
    let mut selection = UsageSnapshotQuery {
        project_id: context.project.clone(),
        target_host_id: context.host.clone(),
        app_id: *app,
        provider_id: provider.clone(),
        kind: None,
        account_id: None,
    };
    let mut refresh_failure = None;
    if refresh.is_some() {
        if let Ok(initial) = gateway_app_usage::GatewayAppUsageClient::new(client.transport().clone())
            .apps_usage_snapshot(&selection, &context.token).await
            && let [kind] = initial.capabilities.as_slice()
        {
            selection.kind = Some(*kind);
        }
        refresh_failure = refresh_one(client, &selection, &context.token).await.err();
    }
    let snapshot = read_snapshot(client, &selection, &context.token).await;
    Ok(vec![CardSnapshot::new(selection, snapshot, refresh_failure)])
}

#[cfg(target_arch = "wasm32")]
pub async fn read(
    _client: &GatewayClient,
    _context: &QueryContext,
    _target: &Target,
    _refresh: Option<&str>,
) -> CardResult {
    Err(Failure::Unsupported)
}

#[cfg(test)]
#[path="apps_usage_cards_tests.rs"]
mod tests;

pub use view::Message as ViewMessage;
