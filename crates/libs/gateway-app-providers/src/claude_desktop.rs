//! Authorized fixed Claude Desktop save/switch operations. No arbitrary command or file API.
use super::*;
use axum::{
    http::HeaderMap,
    routing::{post, put},
};
use std::path::PathBuf;
use vw_api_app_provider_profiles::claude_desktop::*;
#[derive(Clone)]
struct Policy(Option<PathBuf>);
pub fn router() -> Router {
    router_with_policy(std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(PathBuf::from))
}
pub fn router_with_policy(path: Option<PathBuf>) -> Router {
    Router::new()
        .route("/app-providers/claude-desktop/live/import", post(import_live))
        .route("/app-providers/claude-desktop/{id}/form/read", post(read_form))
        .route("/app-providers/claude-desktop/providers/import-claude", post(import_claude))
        .route("/app-providers/claude-desktop/{id}/config", put(save))
        .route("/app-providers/claude-desktop/{id}/switch", post(switch))
        .route("/app-providers/claude-desktop/{id}/reapply", post(reapply))
        .layer(DefaultBodyLimit::max(32 * 1024))
        .layer(Extension(Policy(path)))
}
async fn save(
    Extension(policy): Extension<Policy>,
    Extension(tenant): Extension<TenantScope>,
    db: Option<Extension<GlobalDatabase>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Json<ClaudeDesktopWrite>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = body else { return StatusCode::BAD_REQUEST.into_response() };
    respond(
        tokio::task::spawn_blocking(move || {
            execute(policy, tenant, db, headers, id, Some(request), None)
        })
        .await,
    )
}
async fn switch(
    Extension(policy): Extension<Policy>,
    Extension(tenant): Extension<TenantScope>,
    db: Option<Extension<GlobalDatabase>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Json<ClaudeDesktopTarget>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = body else { return StatusCode::BAD_REQUEST.into_response() };
    respond(
        tokio::task::spawn_blocking(move || {
            execute(
                policy,
                tenant,
                db,
                headers,
                id,
                None,
                Some((request, ClaudeDesktopActivation::Switch)),
            )
        })
        .await,
    )
}
async fn reapply(
    Extension(policy): Extension<Policy>,
    Extension(tenant): Extension<TenantScope>,
    db: Option<Extension<GlobalDatabase>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Json<ClaudeDesktopTarget>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = body else { return StatusCode::BAD_REQUEST.into_response() };
    respond(
        tokio::task::spawn_blocking(move || {
            execute(
                policy,
                tenant,
                db,
                headers,
                id,
                None,
                Some((request, ClaudeDesktopActivation::IfCurrent)),
            )
        })
        .await,
    )
}
fn respond(
    result: Result<Result<ClaudeDesktopResult, StatusCode>, tokio::task::JoinError>,
) -> Response {
    match result {
        Ok(Ok(r)) => Json(r).into_response(),
        Ok(Err(s)) => s.into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}
#[cfg(not(target_os = "macos"))]
fn execute(
    _: Policy,
    _: TenantScope,
    _: Option<Extension<GlobalDatabase>>,
    _: HeaderMap,
    _: String,
    _: Option<ClaudeDesktopWrite>,
    _: Option<(ClaudeDesktopTarget, ClaudeDesktopActivation)>,
) -> Result<ClaudeDesktopResult, StatusCode> {
    Err(StatusCode::NOT_IMPLEMENTED)
}
#[cfg(target_os = "macos")]
fn execute(
    policy: Policy,
    tenant: TenantScope,
    db: Option<Extension<GlobalDatabase>>,
    headers: HeaderMap,
    id: String,
    write: Option<ClaudeDesktopWrite>,
    operation: Option<(ClaudeDesktopTarget, ClaudeDesktopActivation)>,
) -> Result<ClaudeDesktopResult, StatusCode> {
    use vw_agent_apps::providers::{
        claude_desktop::ClaudeDesktopFiles,
        live::{commit::*, write_guard::WriteError},
    };
    let (host, activation) = match (&write, &operation) {
        (Some(w), _) => (&w.target_host_id, w.activation),
        (_, Some((t, a))) => (&t.target_host_id, *a),
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    let (home, root) = crate::authorization::provider_editor_context(
        policy.0.as_deref(),
        &headers,
        &tenant,
        host,
        true,
    )?;
    let database = match db {
        Some(Extension(db)) => db,
        None => GlobalDatabase::for_home(&agent_paths::paths().home)
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?,
    };
    let store = AppProviderStore::new(database).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let before =
        store.claude_desktop_record(&tenant, &id).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if before.as_ref().is_some_and(managed) {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let profile = match &write {
        Some(w) => w.profile.clone(),
        None => serde_json::from_value(
            before
                .as_ref()
                .and_then(|r| r.get("claude_desktop"))
                .cloned()
                .ok_or(StatusCode::NOT_FOUND)?,
        )
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?,
    };
    if profile.name.trim().is_empty()
        || profile.name.len() > 128
        || profile.name.chars().any(char::is_control)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    vw_agent_apps::providers::claude_desktop::settings(&profile)
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    // Catalog-only requests do not provision host directories or transaction state.
    let mut live = None;
    if activation != ClaudeDesktopActivation::CatalogOnly {
        let mut files = ClaudeDesktopFiles::open(&home).map_err(|_| StatusCode::CONFLICT)?;
        let tx = ProviderTransactions::new(
            &root,
            ExecutionHostId::new(host).map_err(|_| StatusCode::BAD_REQUEST)?,
        )
        .map_err(|_| StatusCode::CONFLICT)?;
        if tx.recover(&mut files.guard).map_err(|_| StatusCode::CONFLICT)?.is_some() {
            return Ok(ClaudeDesktopResult {
                catalog_saved: false,
                live: ClaudeDesktopLiveResult::RecoveryRequired,
            });
        }
        let state = tx.state(AppId::ClaudeDesktop).map_err(|_| StatusCode::CONFLICT)?;
        if state.mode_tenant.as_ref().is_some_and(|t| t != &tenant)
            || state.pointer.as_ref().is_some_and(|p| p.tenant != tenant)
        {
            return Err(StatusCode::CONFLICT);
        }
        let eligible = match activation {
            ClaudeDesktopActivation::First => state.pointer.is_none(),
            ClaudeDesktopActivation::IfCurrent => {
                state.pointer.as_ref().is_some_and(|p| p.id == id)
            }
            _ => true,
        };
        if eligible {
            files.preflight(&profile, &state).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
            live = Some((files, tx, state));
        }
    }
    let previous = live
        .as_ref()
        .and_then(|(_, _, state)| state.pointer.as_ref())
        .map(|p| store.claude_desktop_record(&tenant, &p.id))
        .transpose()
        .map_err(|_| StatusCode::CONFLICT)?
        .flatten();
    if previous.as_ref().is_some_and(managed) {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    if live.as_ref().is_some_and(|(_, _, state)| state.pointer.is_some()) && previous.is_none() {
        return Err(StatusCode::CONFLICT);
    }
    let saved = if write.is_some() {
        store
            .claude_desktop_save(&tenant, &id, &profile, before.as_ref())
            .map_err(|_| StatusCode::CONFLICT)?
    } else {
        before.ok_or(StatusCode::NOT_FOUND)?
    };
    let Some((mut files, tx, state)) = live else {
        return Ok(ClaudeDesktopResult {
            catalog_saved: write.is_some(),
            live: ClaudeDesktopLiveResult::NotAttempted,
        });
    };
    let unchanged = || {
        store.claude_desktop_record(&tenant, &id).ok().flatten().as_ref() == Some(&saved)
            && state.pointer.as_ref().filter(|p| p.id != id).is_none_or(|p| {
                store.claude_desktop_record(&tenant, &p.id).ok().flatten() == previous
            })
    };
    let result = files.apply(&tx, &tenant, &state, &id, &profile, unchanged);
    let live = match result {
        Ok(()) => ClaudeDesktopLiveResult::Applied,
        Err(WriteError::Recovered) => ClaudeDesktopLiveResult::RecoveryRequired,
        Err(_) => {
            if tx.pending(AppId::ClaudeDesktop).ok().flatten().is_some() {
                ClaudeDesktopLiveResult::RecoveryRequired
            } else {
                ClaudeDesktopLiveResult::Failed
            }
        }
    };
    Ok(ClaudeDesktopResult { catalog_saved: write.is_some(), live })
}

fn managed(row: &serde_json::Value) -> bool {
    row
            .pointer("/meta/apiFormat")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|v| !v.is_empty() && v != "anthropic")
        || row.pointer("/meta/isFullUrl").is_some_and(|v| v == true)
        || row.pointer("/meta/providerType").is_some()
        || row.pointer("/meta/authBinding").is_some()
        || row.pointer("/meta/liveConfigManaged").is_some_and(|v| v == true)
}

async fn import_live(
    Extension(policy): Extension<Policy>,
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
    body: Result<Json<ClaudeDesktopTarget>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = body else { return StatusCode::BAD_REQUEST.into_response() };
    if let Err(status) = crate::authorization::provider_editor_context(
        policy.0.as_deref(),
        &headers,
        &tenant,
        &request.target_host_id,
        true,
    ) {
        return status.into_response();
    }
    match vw_agent_apps::providers::claude_desktop::generic_import() {
        Err(code) => (StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({"code":code})))
            .into_response(),
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
    }
}

async fn import_claude(
    Extension(policy): Extension<Policy>,
    Extension(tenant): Extension<TenantScope>,
    database: Option<Extension<GlobalDatabase>>,
    headers: HeaderMap,
    body: Result<Json<ClaudeDesktopTarget>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = body else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if let Err(status) = crate::authorization::provider_editor_context(
        policy.0.as_deref(), &headers, &tenant, &request.target_host_id, true,
    ) {
        return status.into_response();
    }
    match tokio::task::spawn_blocking(move || {
        let store = store(database).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        store.desktop_import_claude(&tenant).map_err(|_| StatusCode::CONFLICT)
    })
    .await
    {
        Ok(Ok(imported)) => Json(DesktopImportResult { imported }).into_response(),
        Ok(Err(status)) => status.into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn read_form(
    Extension(policy): Extension<Policy>,
    Extension(tenant): Extension<TenantScope>,
    database: Option<Extension<GlobalDatabase>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Json<ClaudeDesktopTarget>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = body else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match tokio::task::spawn_blocking(move || {
        let (_, root) = crate::authorization::provider_editor_context(
            policy.0.as_deref(), &headers, &tenant, &request.target_host_id, false,
        )?;
        #[cfg(target_os = "macos")]
        {
            use vw_agent_apps::providers::live::commit::{ExecutionHostId, ProviderTransactions};
            let host = ExecutionHostId::new(&request.target_host_id).map_err(|_| StatusCode::BAD_REQUEST)?;
            if let Some(tx) = ProviderTransactions::open_existing(&root, host)
                .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
            {
                let app = AppId::ClaudeDesktop;
                let state = tx.state(app).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
                let pending = tx.pending(app).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
                if state.project_scope.is_some()
                    || pending.is_some_and(|pending| pending.target.project_scope.is_some())
                {
                    return Err(StatusCode::CONFLICT);
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = root;
        let row = store(database)
            .and_then(|store| store.claude_desktop_record(&tenant, &id))
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
            .ok_or(StatusCode::NOT_FOUND)?;
        let profile: ClaudeDesktopProfile = serde_json::from_value(
            row.get("claude_desktop").cloned().ok_or(StatusCode::UNPROCESSABLE_ENTITY)?,
        )
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
        vw_agent_apps::providers::claude_desktop::settings(&profile)
            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
        let (base_url, official) = match profile.config {
            ClaudeDesktopConfig::Official {} => (String::new(), true),
            ClaudeDesktopConfig::ThirdParty { base_url, .. } => (base_url, false),
        };
        Ok::<_, StatusCode>(DesktopFormView {
            name: profile.name,
            base_url,
            official,
            direct_editable: !managed(&row),
        })
    })
    .await
    {
        Ok(Ok(view)) => ([(axum::http::header::CACHE_CONTROL, "no-store")], Json(view)).into_response(),
        Ok(Err(status)) => status.into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}
