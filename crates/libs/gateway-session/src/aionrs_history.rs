//! Read the gateway-owned transcript before appending this AionRS turn.
use crate::stream_host::StreamHost;
use gateway_types::ApiError;
use serde_json::Value;
use session_ui_types::ChatMessage;
use vw_api_transport::id::TenantScope;

fn validate_scope(
    info: &session_info::Info,
    session: &str,
    project: &str,
    directory: &str,
) -> Result<(), ApiError> {
    let same_directory = info.directory == directory || {
        let stored = std::fs::canonicalize(&info.directory).ok();
        stored.is_some() && stored == std::fs::canonicalize(directory).ok()
    };
    if info.id != session || info.project_id != project || !same_directory {
        return Err(ApiError::bad_request("AionRS history belongs to another session scope"));
    }
    Ok(())
}

fn validate_tenant(tenant: &TenantScope) -> Result<(), ApiError> {
    if session_store::ui_store::current_tenant_scope() != *tenant {
        return Err(ApiError::bad_request("AionRS history tenant changed"));
    }
    Ok(())
}

pub(super) fn latest_user(messages: &[Value]) -> Result<&Value, ApiError> {
    messages
        .last()
        .filter(|message| message["role"] == "user")
        .ok_or_else(|| ApiError::bad_request("AionRS continuation requires a new user message"))
}

pub(super) async fn load<H: StreamHost>(
    tenant: &TenantScope,
    project: &str,
    directory: &str,
    session: &str,
) -> Result<(Vec<ChatMessage>, Vec<Value>), ApiError> {
    validate_tenant(tenant)?;
    let scope = tenant.clone();
    let id = session.to_owned();
    let info = agent_database::run_isolated(move || {
        session_store::ui_store::load_agent_session_any_for_tenant_fallible(&scope, &id)
    })
    .await
    .map_err(|_| ApiError::internal("AionRS history unavailable"))?
    .map_err(|_| ApiError::internal("AionRS history unavailable"))?;
    let Some(info) = info else { return Ok((Vec::new(), Vec::new())) };
    validate_scope(&info, session, project, directory)?;
    // This projection already locks persisted history, checks the current project
    // and directory, and serializes completed tool results as context only.
    H::load_fork_history(&info)
        .await
        .map_err(|_| ApiError::bad_request("AionRS persisted history could not be restored"))
}

#[cfg(test)]
#[path = "aionrs_history_tests.rs"]
mod tests;
