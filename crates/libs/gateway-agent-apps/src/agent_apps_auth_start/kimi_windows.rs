//! User-initiated native Kimi login. Supplier terminal-auth commands are never consumed.
use super::{AuthErrorCode, AuthService, FlowError, PolicyFile, TenantScope};
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, Query},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::oneshot;
use vw_api_app_auth::{KimiWindowsLoginPhase as Phase, KimiWindowsLoginRequest as Start};

mod process;

const PREFIX: &str = "/v1/agent-apps/auth/kimi/windows-terminal";
const RETENTION: Duration = Duration::from_secs(60);
const MAX_SESSIONS: usize = 32;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    host_id: String,
    service: Option<AuthService>,
}

#[derive(Clone, PartialEq, Eq)]
struct Owner {
    tenant: TenantScope,
    principal: String,
    host: String,
}

// Deliberately no Debug: the terminal can contain a device challenge.
#[derive(Clone, Serialize)]
struct Snapshot {
    id: String,
    title: &'static str,
    phase: Phase,
    output: String,
    truncated: bool,
    exit_code: Option<i32>,
    #[serde(skip)]
    finished: Option<Instant>,
    #[serde(skip)]
    hide_output: bool,
}

impl Snapshot {
    fn running(id: String) -> Self {
        Self {
            id,
            title: "Kimi Code",
            phase: Phase::Running,
            output: String::new(),
            truncated: false,
            exit_code: None,
            finished: None,
            hide_output: false,
        }
    }

    fn clear_challenge(&mut self) {
        self.hide_output = true;
        self.output.clear();
    }
}

struct Entry {
    owner: Owner,
    snapshot: Arc<Mutex<Snapshot>>,
    cancel: Option<oneshot::Sender<()>>,
}

#[derive(Default)]
struct Sessions(Mutex<HashMap<String, Entry>>);

impl Sessions {
    fn entry<'a>(
        entries: &'a mut HashMap<String, Entry>,
        owner: &Owner,
        id: &str,
    ) -> Result<&'a mut Entry, AuthErrorCode> {
        entries.get_mut(id).filter(|entry| &entry.owner == owner).ok_or(AuthErrorCode::NotFound)
    }

    fn prune(entries: &mut HashMap<String, Entry>) {
        entries.retain(|_, entry| {
            entry.snapshot.lock().finished.is_none_or(|finished| finished.elapsed() < RETENTION)
        });
    }

    fn get(&self, owner: &Owner, id: &str) -> Result<Snapshot, AuthErrorCode> {
        let mut entries = self.0.lock();
        Self::prune(&mut entries);
        Ok(Self::entry(&mut entries, owner, id)?.snapshot.lock().clone())
    }

    fn cancel(&self, owner: &Owner, id: &str) -> Result<(), AuthErrorCode> {
        let mut entries = self.0.lock();
        let entry = Self::entry(&mut entries, owner, id)?;
        entry.snapshot.lock().clear_challenge();
        if let Some(cancel) = entry.cancel.take() {
            let _ = cancel.send(());
        }
        Ok(())
    }

    fn start(&self, owner: Owner, prepared: process::Prepared) -> Result<Snapshot, AuthErrorCode> {
        let mut entries = self.0.lock();
        Self::prune(&mut entries);
        if entries.len() >= MAX_SESSIONS
            || entries
                .values()
                .any(|entry| entry.owner == owner && entry.snapshot.lock().phase == Phase::Running)
        {
            return Err(AuthErrorCode::Conflict);
        }
        let id = uuid::Uuid::new_v4().to_string();
        let snapshot = Snapshot::running(id.clone());
        let state = Arc::new(Mutex::new(snapshot.clone()));
        let (cancel, cancelled) = oneshot::channel();
        // Acknowledgement follows the real contained spawn, never a queued command.
        process::spawn(prepared, state.clone(), cancelled)?;
        entries.insert(id, Entry { owner, snapshot: state, cancel: Some(cancel) });
        Ok(snapshot)
    }
}

pub(crate) fn routes() -> Router {
    Router::new()
        .route(PREFIX, post(start))
        .route(&format!("{PREFIX}/{{id}}"), get(read).delete(cancel))
        .layer(DefaultBodyLimit::max(1024))
        .layer(Extension(Arc::new(Sessions::default())))
}

async fn authorize(
    policy: PolicyFile,
    tenant: TenantScope,
    headers: HeaderMap,
    target: Target,
) -> Result<(Owner, PathBuf), FlowError> {
    if target.service.is_some_and(|service| service != AuthService::KimiOauth) {
        return Err(AuthErrorCode::InvalidInput.into());
    }
    tokio::task::spawn_blocking(move || {
        let host = super::super::auth_access::authorize_auth_flow_start(
            policy.0.as_deref(),
            &headers,
            &tenant,
            &target.host_id,
            AuthService::KimiOauth,
        )
        .map_err(FlowError::access)?;
        if target.host_id != host.id {
            return Err(AuthErrorCode::NotFound.into());
        }
        let principal = tenant.user_id().as_ref().to_owned();
        Ok((Owner { tenant, principal, host: host.id }, host.credential_root))
    })
    .await
    .map_err(|_| AuthErrorCode::ExecutionHostUnavailable)?
}

async fn start(
    Extension(policy): Extension<PolicyFile>,
    Extension(tenant): Extension<TenantScope>,
    Extension(sessions): Extension<Arc<Sessions>>,
    headers: HeaderMap,
    Query(target): Query<Target>,
    Json(input): Json<Start>,
) -> Result<(StatusCode, Json<Snapshot>), FlowError> {
    let (owner, root) = authorize(policy, tenant, headers, target).await?;
    let prepare_owner = owner.clone();
    let prepared =
        tokio::task::spawn_blocking(move || process::prepare(&prepare_owner, &root, input.region))
            .await
            .map_err(|_| AuthErrorCode::ExecutionHostUnavailable)??;
    Ok((StatusCode::CREATED, Json(sessions.start(owner, prepared)?)))
}

async fn read(
    Extension(policy): Extension<PolicyFile>,
    Extension(tenant): Extension<TenantScope>,
    Extension(sessions): Extension<Arc<Sessions>>,
    headers: HeaderMap,
    Query(target): Query<Target>,
    Path(id): Path<String>,
) -> Result<Json<Snapshot>, FlowError> {
    let (owner, _) = authorize(policy, tenant, headers, target).await?;
    Ok(Json(sessions.get(&owner, &id)?))
}

async fn cancel(
    Extension(policy): Extension<PolicyFile>,
    Extension(tenant): Extension<TenantScope>,
    Extension(sessions): Extension<Arc<Sessions>>,
    headers: HeaderMap,
    Query(target): Query<Target>,
    Path(id): Path<String>,
) -> Result<StatusCode, FlowError> {
    let (owner, _) = authorize(policy, tenant, headers, target).await?;
    sessions.cancel(&owner, &id)?;
    Ok(StatusCode::ACCEPTED)
}

#[cfg(test)]
mod tests;
