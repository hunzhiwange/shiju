use axum::http::HeaderMap;
use serde::Deserialize;
use vw_api_transport::id::TenantScope;
use vw_api_session::session::GatewaySessionCreateBody;

use gateway_types::ApiError;
use gateway_instance::host::InstanceQuery;
use crate::session_host::SessionHost;

use permission_types as permission_next;
use session_info as session;
use storage_types as storage;
use session_port::LifecycleError;


pub fn session_api_error(e: session::Error) -> ApiError {
    match e {
        session::Error::Storage(storage::Error::NotFound(_)) => {
            ApiError::not_found(e.to_string())
        }
        _ => ApiError::bad_request(e.to_string()),
    }
}

pub fn lifecycle_api_error(error: LifecycleError) -> ApiError {
    match &error {
        LifecycleError::SessionNotFound { .. }
        | LifecycleError::SessionOwnershipMismatch { .. }
        | LifecycleError::Session(session::Error::Storage(
            storage::Error::NotFound(_),
        )) => ApiError::not_found(error.to_string()),
        _ => ApiError::bad_request(error.to_string()),
    }
}

pub fn has_explicit_directory(query: &InstanceQuery, headers: &HeaderMap) -> bool {
    if query.directory.as_deref().is_some_and(|d| !d.trim().is_empty()) {
        return true;
    }

    headers.get("x-directory").and_then(|v| v.to_str().ok()).is_some_and(|d| !d.trim().is_empty())
}

#[derive(Debug, Deserialize)]
pub struct UiSessionListQuery {
    pub directory: Option<String>,
    #[serde(rename = "projectID")]
    pub project_id: Option<vw_api_transport::ProjectId>,
    pub roots: Option<bool>,
    pub start: Option<u64>,
    pub search: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct UiSessionCreateBody {
    #[serde(flatten)]
    pub session: GatewaySessionCreateBody,
    pub permission: Option<permission_next::Ruleset>,
}

pub fn resolve_scope_from_query<H: SessionHost>(
    tenant: &TenantScope,
    query: &InstanceQuery,
    headers: &HeaderMap,
) -> Option<String> {
    let dir = H::resolve_directory(query, headers);
    H::resolve_scope(tenant, Some(&dir), None)
}
