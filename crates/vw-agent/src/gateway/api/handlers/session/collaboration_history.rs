use super::collaboration::{CatalogQuery, directory};
use crate::gateway::ApiError;
use axum::{
    Extension, Json, Router,
    extract::{Path, Query},
    http::HeaderMap,
    routing::{get, post},
};
use gateway_session::{CollaborationDetail, CollaborationRunPage, collaboration::history::History};
use vw_api_transport::{ProjectScope, TenantScope};

pub(super) fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/chat/collaboration/runs", get(project_runs))
        .route("/chat/collaboration/stream/{request_id}/stop", post(stop_pending))
        .route("/session/{session_id}/collaborations", get(session_runs))
        .route("/session/{session_id}/collaborations/{run_id}", get(detail))
        .route("/session/{session_id}/collaborations/{run_id}/stop", post(stop))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoryQuery {
    directory: Option<String>,
    cursor: Option<String>,
    limit: Option<usize>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Stop {
    expected_seq: u64,
}

fn denied() -> ApiError {
    ApiError::not_found("denied")
}

async fn authorized<T: Send + 'static>(
    tenant: TenantScope,
    headers: HeaderMap,
    query: HistoryQuery,
    parent: Option<String>,
    apply: impl FnOnce(History, Option<String>, HistoryQuery) -> Result<T, ApiError> + Send + 'static,
) -> Result<Json<T>, ApiError> {
    let bound = if let Some(id) = parent.clone() {
        let scope = tenant.clone();
        Some(
            agent_database::run_isolated(move || {
                session_store::ui_store::load_agent_session_any_for_tenant_fallible(&scope, &id)
            })
            .await
            .map_err(|_| denied())?
            .map_err(|_| denied())?
            .filter(|info| info.is_user_navigable())
            .ok_or_else(denied)?,
        )
    } else {
        None
    };
    let dir = directory(
        &CatalogQuery { directory: query.directory.clone(), ..Default::default() },
        &headers,
        bound.as_ref().map(|info| info.directory.as_str()),
    )?;
    let project = crate::project::accessible_projects(&tenant)
        .await
        .map_err(|_| denied())?
        .into_iter()
        .find(|p| {
            bound.as_ref().is_none_or(|info| info.project_id == p.id)
                && (p.worktree == dir || p.sandboxes.contains(&dir))
        })
        .ok_or_else(denied)?;
    let scope = ProjectScope::new(tenant, project.id.into()).map_err(|_| denied())?;
    agent_database::run_isolated(move || apply(History::new(scope, dir)?, parent, query))
        .await
        .map_err(|_| ApiError::internal("collaboration history unavailable"))?
        .map(Json)
}

fn page(
    history: History,
    parent: Option<String>,
    query: HistoryQuery,
) -> Result<CollaborationRunPage, ApiError> {
    history.list(parent.as_deref(), query.cursor.as_deref(), query.limit.unwrap_or(20))
}

async fn project_runs(
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
    Query(query): Query<HistoryQuery>,
) -> Result<Json<CollaborationRunPage>, ApiError> {
    authorized(tenant, headers, query, None, page).await
}

async fn session_runs(
    Extension(tenant): Extension<TenantScope>,
    Path(parent): Path<String>,
    headers: HeaderMap,
    Query(query): Query<HistoryQuery>,
) -> Result<Json<CollaborationRunPage>, ApiError> {
    authorized(tenant, headers, query, Some(parent), page).await
}

async fn detail(
    Extension(tenant): Extension<TenantScope>,
    Path((parent, id)): Path<(String, String)>,
    headers: HeaderMap,
    Query(query): Query<HistoryQuery>,
) -> Result<Json<CollaborationDetail>, ApiError> {
    authorized(tenant, headers, query, Some(parent), move |h, parent, _| {
        h.detail(&parent.ok_or_else(denied)?, &id, None)
    })
    .await
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PendingStop {
    parent_session_id: Option<String>,
}

async fn stop_pending(
    Extension(tenant): Extension<TenantScope>,
    Path(request_id): Path<String>,
    headers: HeaderMap,
    Query(query): Query<HistoryQuery>,
    Json(body): Json<PendingStop>,
) -> Result<Json<serde_json::Value>, ApiError> {
    authorized(tenant, headers, query, body.parent_session_id, move |history, parent, _| {
        let cancelled = history.stop_pending(&request_id, parent.as_deref())?;
        Ok(serde_json::json!({ "cancelled": cancelled }))
    })
    .await
}

async fn stop(
    Extension(tenant): Extension<TenantScope>,
    Path((parent, id)): Path<(String, String)>,
    headers: HeaderMap,
    Query(query): Query<HistoryQuery>,
    Json(body): Json<Stop>,
) -> Result<Json<CollaborationDetail>, ApiError> {
    authorized(tenant, headers, query, Some(parent), move |h, parent, _| {
        h.detail(&parent.ok_or_else(denied)?, &id, Some(body.expected_seq))
    })
    .await
}

#[cfg(test)]
#[path = "collaboration_history_tests.rs"]
mod tests;
