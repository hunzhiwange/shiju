use crate::host;
use crate::usage as u;
use app_lifecycle::operations::{Operation, OperationFailure, Phase};
use axum::{
    Extension, Json, Router,
    extract::Path,
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};
use u::scan_jobs::ScanOwner;
use {vw_api_transport::TenantScope, vw_api_transport::id::TaskId};

#[derive(Clone)]
struct Policy(Option<PathBuf>, crate::Host);
pub(super) struct Job {
    pub(super) owner: ScanOwner,
    pub(super) operation: Operation,
    pub(super) result: std::sync::Arc<Mutex<Option<Value>>>,
}
static JOBS: OnceLock<Mutex<HashMap<String, Job>>> = OnceLock::new();
pub(super) fn jobs() -> &'static Mutex<HashMap<String, Job>> {
    JOBS.get_or_init(Default::default)
}
type Response = Result<Json<Value>, StatusCode>;
fn unavailable<T>(_: T) -> StatusCode {
    StatusCode::SERVICE_UNAVAILABLE
}

pub(super) fn router(host: crate::Host) -> Router {
    Router::new()
        .route("/usage/scans/last", get(last))
        .route("/usage/jobs/{id}", get(job))
        .route("/usage/jobs/{id}/cancel", post(cancel))
        .route("/usage/settings", get(settings).put(save_settings))
        .route("/usage/settings/scan", get(scan_preferences).put(save_scan_preferences))
        .route("/usage/maintenance/codex-rebuild", post(rebuild))
        .route("/usage/maintenance/rollup", post(rollup))
        .route("/usage/maintenance/backfill", post(backfill))
        .route_layer(axum::middleware::from_fn(crate::without_query))
        .layer(Extension(Policy(
            std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(PathBuf::from),
            host,
        )))
}
fn owner(
    policy: &Policy,
    tenant: TenantScope,
    headers: &HeaderMap,
) -> Result<ScanOwner, StatusCode> {
    (policy.1.authorized_owner)(policy.0.as_deref(), tenant, headers)
}
async fn last(
    Extension(p): Extension<Policy>,
    Extension(t): Extension<TenantScope>,
    h: HeaderMap,
) -> Response {
    tokio::task::spawn_blocking(move || {
        let o = owner(&p, t, &h)?;
        let schedules = (p.1.schedules)().lock().map_err(unavailable)?;
        let timestamp = schedules
            .get(&o)
            .map(|s| s.last_complete_scan())
            .transpose()
            .map_err(unavailable)?
            .flatten();
        Ok(Json(json!({"last_complete_scan": timestamp})))
    })
    .await
    .map_err(unavailable)?
}
async fn job(
    Extension(p): Extension<Policy>,
    Extension(t): Extension<TenantScope>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    lookup(p, t, h, id, false).await
}
async fn cancel(
    Extension(p): Extension<Policy>,
    Extension(t): Extension<TenantScope>,
    h: HeaderMap,
    Path(id): Path<String>,
    Json(_): Json<JobRequest>,
) -> Response {
    lookup(p, t, h, id, true).await
}
async fn lookup(p: Policy, t: TenantScope, h: HeaderMap, id: String, cancel: bool) -> Response {
    tokio::task::spawn_blocking(move || {
        let o = owner(&p,t,&h)?;
        let map = jobs().lock().map_err(unavailable)?;
        if let Some(j) = map.get(&id).filter(|j| j.owner == o) {
            (p.1.authorize_maintenance)(p.0.as_deref(),&h,&o.scope,&o.target_host)?;
            if cancel { j.operation.cancel(); }
            let progress = j.operation.snapshot();
            return Ok(Json(json!({"task_id":id,"status":progress.status,"phase":format!("{:?}",progress.phase),"result":j.result.lock().map_err(unavailable)?.clone()})));
        }
        drop(map);
        let schedules = (p.1.schedules)().lock().map_err(unavailable)?;
        let schedule = schedules.get(&o).ok_or(StatusCode::NOT_FOUND)?;
        let id = TaskId::from(id);
        let result = if cancel { schedule.cancel(&id) } else { schedule.job(&id) };
        Ok(Json(serde_json::to_value(result.map_err(|_| StatusCode::NOT_FOUND)?).map_err(unavailable)?))
    }).await.map_err(unavailable)?
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsUpdate {
    app: String,
    expected_revision: u64,
    settings: u::source_settings::UsageSourceSettings,
}
async fn settings(
    Extension(p): Extension<Policy>,
    Extension(t): Extension<TenantScope>,
    h: HeaderMap,
) -> Response {
    tokio::task::spawn_blocking(move || {
        let o = owner(&p,t,&h)?;
        let db = (p.1.database)().map_err(unavailable)?;
        agent_usage::context::ensure_usage_store_schema(&db).map_err(unavailable)?;
        db.with_sqlite_connection(|connection| {
            let result = (|| -> Response {
                let mut rows = Vec::new();
                for app in (p.1.apps)() {
                    let state = u::source_settings::load_source_settings(connection,&o.scope,&o.target_host,app).map_err(unavailable)?;
                    rows.push(json!({"app":app,"settings":state.settings,"revision":state.settings_revision}));
                }
                Ok(Json(json!(rows)))
            })();
            Ok(result)
        }).map_err(unavailable)?
    }).await.map_err(unavailable)?
}
async fn save_settings(
    Extension(p): Extension<Policy>,
    Extension(t): Extension<TenantScope>,
    h: HeaderMap,
    Json(r): Json<SettingsUpdate>,
) -> Response {
    tokio::task::spawn_blocking(move || {
        let o = owner(&p, t, &h)?;
        (p.1.authorize_maintenance)(p.0.as_deref(), &h, &o.scope, &o.target_host)?;
        if !(p.1.apps)().iter().any(|app| *app == r.app) {
            return Err(StatusCode::BAD_REQUEST);
        }
        let db = (p.1.database)().map_err(unavailable)?;
        agent_usage::context::ensure_usage_store_schema(&db).map_err(unavailable)?;
        db.with_sqlite_connection_mut(|c| {
            let result = (|| -> Response {
                let s = u::source_settings::save_source_settings(
                    c,
                    &o.scope,
                    &o.target_host,
                    &r.app,
                    r.expected_revision,
                    r.settings,
                )
                .map_err(|e| match e {
                    u::source_settings::SourceSettingsError::RevisionConflict => {
                        StatusCode::CONFLICT
                    }
                    u::source_settings::SourceSettingsError::InvalidInput => {
                        StatusCode::BAD_REQUEST
                    }
                    _ => StatusCode::SERVICE_UNAVAILABLE,
                })?;
                Ok(Json(json!({"settings":s.settings,"revision":s.settings_revision})))
            })();
            Ok(result)
        })
        .map_err(unavailable)?
    })
    .await
    .map_err(unavailable)?
}
async fn scan_preferences(
    Extension(p): Extension<Policy>,
    Extension(t): Extension<TenantScope>,
    h: HeaderMap,
) -> Response {
    tokio::task::spawn_blocking(move || {
        let o = owner(&p, t, &h)?;
        let db = (p.1.database)().map_err(unavailable)?;
        agent_usage::context::ensure_usage_store_schema(&db).map_err(unavailable)?;
        db.with_sqlite_connection(|c| {
            let result = (|| -> Response {
                if let Some(preferences) =
                    u::source_settings::load_scan_preferences(c, &o.scope, &o.target_host)
                        .map_err(unavailable)?
                {
                    return Ok(Json(json!(preferences)));
                }
                let sources = (p.1.apps)()
                    .into_iter()
                    .map(|app| {
                        u::source_settings::load_source_settings(c, &o.scope, &o.target_host, app)
                            .map(|state| state.settings)
                            .map_err(unavailable)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Json(json!(u::source_settings::UsageScanPreferences {
                    enabled: true,
                    refresh_seconds: u::source_settings::scan_refresh_seconds(sources.into_iter()),
                })))
            })();
            Ok(result)
        })
        .map_err(unavailable)?
    })
    .await
    .map_err(unavailable)?
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScanPreferencesUpdate {
    enabled: bool,
    refresh_seconds: u32,
}

async fn save_scan_preferences(
    Extension(p): Extension<Policy>,
    Extension(t): Extension<TenantScope>,
    h: HeaderMap,
    Json(update): Json<ScanPreferencesUpdate>,
) -> Response {
    tokio::task::spawn_blocking(move || {
        let preferences = u::source_settings::UsageScanPreferences {
            enabled: update.enabled,
            refresh_seconds: update.refresh_seconds,
        };
        let o = owner(&p, t, &h)?;
        (p.1.authorize_maintenance)(p.0.as_deref(), &h, &o.scope, &o.target_host)?;
        let db = (p.1.database)().map_err(unavailable)?;
        agent_usage::context::ensure_usage_store_schema(&db).map_err(unavailable)?;
        db.with_sqlite_connection(|c| {
            let result = (|| -> Response {
                u::source_settings::save_scan_preferences(c, &o.scope, &o.target_host, preferences)
                    .map_err(|error| match error {
                        u::source_settings::SourceSettingsError::InvalidInput => {
                            StatusCode::BAD_REQUEST
                        }
                        _ => StatusCode::SERVICE_UNAVAILABLE,
                    })?;
                Ok(Json(json!(preferences)))
            })();
            Ok(result)
        })
        .map_err(unavailable)?
    })
    .await
    .map_err(unavailable)?
}

#[derive(Clone, Copy)]
enum Maintenance {
    Rebuild,
    Rollup,
    Backfill,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JobRequest {}
macro_rules! submit_handler {
    ($name:ident, $kind:ident) => {
        async fn $name(
            Extension(p): Extension<Policy>,
            Extension(t): Extension<TenantScope>,
            h: HeaderMap,
            Json(_): Json<JobRequest>,
        ) -> Result<(StatusCode, Json<Value>), StatusCode> {
            submit(p, t, h, Maintenance::$kind).await
        }
    };
}
submit_handler!(rebuild, Rebuild);
submit_handler!(rollup, Rollup);
submit_handler!(backfill, Backfill);
async fn submit(
    p: Policy,
    t: TenantScope,
    h: HeaderMap,
    kind: Maintenance,
) -> Result<(StatusCode, Json<Value>), StatusCode> {
    let host_context = p.1;
    let (o, home, instances) = tokio::task::spawn_blocking(move || {
        let o = owner(&p, t, &h)?;
        let (_, home, instances, _) =
            (p.1.authorize_maintenance)(p.0.as_deref(), &h, &o.scope, &o.target_host)?;
        Ok::<_, StatusCode>((o, home, instances))
    })
    .await
    .map_err(unavailable)??;
    let id = uuid::Uuid::new_v4().to_string();
    let operation = Operation::new();
    let worker = operation.clone();
    let mut map = jobs().lock().map_err(unavailable)?;
    if map.len() >= 64 {
        let terminal = map
            .iter()
            .find(|(_, j)| j.operation.snapshot().phase == Phase::Terminal)
            .map(|(id, _)| id.clone());
        if let Some(id) = terminal {
            map.remove(&id);
        } else {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
    }
    if map.values().any(|j| {
        j.owner.scope == o.scope
            && j.owner.target_host == o.target_host
            && j.operation.snapshot().phase != Phase::Terminal
    }) {
        return Err(StatusCode::CONFLICT);
    }
    map.insert(
        id.clone(),
        Job { owner: o.clone(), operation: operation.clone(), result: Default::default() },
    );
    if operation
        .start_task(async move {
            tokio::task::spawn_blocking(move || {
                let result = execute(host_context, &o, &home, instances, kind, &worker);
                if worker.is_cancelled() {
                    Err(OperationFailure::Cancelled)
                } else {
                    result.map_err(|_| OperationFailure::Failed)
                }
            })
            .await
            .map_err(|_| OperationFailure::Failed)?
        })
        .is_err()
    {
        map.remove(&id);
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok((StatusCode::ACCEPTED, Json(json!({"task_id":id,"status":"queued"}))))
}
fn execute(
    host_context: crate::Host,
    o: &ScanOwner,
    home: &std::path::Path,
    instances: Vec<host::Source>,
    kind: Maintenance,
    operation: &Operation,
) -> anyhow::Result<()> {
    anyhow::ensure!(!operation.is_cancelled(), "cancelled");
    let db = (host_context.database)()?;
    agent_usage::context::ensure_usage_store_schema(&db)?;
    db.with_sqlite_connection_mut(|c| {
        match kind {
            Maintenance::Rollup => {
                u::retention::rollup_and_prune(
                    c,
                    &o.scope,
                    &o.target_host,
                    runtime_time::unix_seconds(),
                    || operation.is_cancelled(),
                )?;
            }
            Maintenance::Backfill => {
                u::pricing_batch::backfill_unknown_costs(c, &o.scope, &o.target_host, 128, || {
                    operation.is_cancelled()
                })
                .map_err(anyhow::Error::msg)?;
            }
            Maintenance::Rebuild => {
                let settings =
                    u::source_settings::load_source_settings(c, &o.scope, &o.target_host, "codex")?;
                anyhow::ensure!(settings.settings.scan_enabled, "scan disabled");
                anyhow::ensure!(
                    instances
                        .iter()
                        .any(|i| i.provider == vw_api_external_session::SessionProvider::Codex),
                    "Codex source not authorized"
                );
                let scope_key = serde_json::to_string(&(&o.scope, &o.target_host))?;
                let mut statement = c.prepare_cached(
                    "SELECT identity_key FROM usage_source_identities WHERE scope_key=?1",
                )?;
                let identities = statement
                    .query_map([scope_key], |r| r.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                drop(statement);
                for identity in identities {
                    let identity: u::store::UsageSourceIdentity = serde_json::from_str(&identity)?;
                    if identity.app == "codex"
                        && identity.kind == vw_api_usage::UsageSourceKind::Native
                    {
                        anyhow::ensure!(
                            instances.iter().any(|i| i.provider
                                == vw_api_external_session::SessionProvider::Codex
                                && i.instance_id == identity.instance_id),
                            "partial Codex authority"
                        );
                    }
                }
                let instances =
                    instances.into_iter().map(|i| (home.to_path_buf(), i)).collect::<Vec<_>>();
                let files = (host_context.discover)(
                    &o.scope,
                    &o.target_host,
                    vw_api_external_session::SessionProvider::Codex,
                    &instances,
                )?;
                let mut lineage = u::codex_lineage::CodexLineage::new(
                    files.iter().map(|f| f.path.clone()).collect(),
                )?;
                u::codex_rebuild::rebuild_codex_usage(
                    c,
                    &o.scope,
                    &o.target_host,
                    &mut lineage,
                    operation,
                    |writer, lineage| {
                        for file in files {
                            let name = file
                                .path
                                .file_name()
                                .ok_or(u::codex_rebuild::CodexRebuildError::InvalidInput)?
                                .to_string_lossy()
                                .into_owned();
                            let key = u::cursors::UsageCursorKey {
                                target_host: o.target_host.clone(),
                                app: "codex".into(),
                                instance_id: file.identity.instance_id,
                                file_identity: name,
                            };
                            u::snapshot_scan::replay_codex(writer, lineage, &key, &file.path)?;
                        }
                        Ok(())
                    },
                )?;
            }
        }
        Ok(())
    })
}
