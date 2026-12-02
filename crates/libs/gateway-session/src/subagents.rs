//! Tenant-scoped, read-only access to native AgentTool child sessions.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use agent_project::instance;
use axum::{Json, extract, http::HeaderMap};
use gateway_instance::host::InstanceQuery;
use gateway_types::ApiError;
use session_engine::binding_store::load_scoped_agent_keys;
use session_engine::child_agent::{
    coordinator::global_child_agent_coordinator,
    run::{child_agent_handoff_from_output, task_summary},
};
use session_engine::runtime::is_successful_finish_reason;
use session_info::Info;
use session_port::SessionScope;
use session_port::child_agent::{ChildAgentTaskSnapshot, ChildAgentTaskState};
use session_store::ui_store;
use session_ui_types::{ChatMessage, ChatRole, ChatSession};
use vw_api_session::session::{GatewaySubagentStatus, GatewaySubagentSummary};
use vw_api_transport::TenantScope;

use crate::session_host::SessionHost;
use crate::shared::{has_explicit_directory, lifecycle_api_error, session_api_error};
use crate::stream::COLLECTED_CHILD_SUCCEEDED;

const MAX_ANCESTRY_DEPTH: usize = 128;

pub async fn list<H: SessionHost>(
    extract::Path(parent_id): extract::Path<String>,
    extract::Query(query): extract::Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<GatewaySubagentSummary>>, ApiError> {
    let scope = request_scope::<H>(&parent_id, &query, &headers).await?;
    H::with_tenant_instance(scope.tenant().clone(), scope_directory(&scope), move || {
        Box::pin(async move {
            let project_id = project_id()?;
            agent_database::run_isolated(move || {
                let parent = scoped_info(&scope, &project_id, &parent_id)?;
                let children =
                    ui_store::load_agent_children(scope.tenant(), &project_id, &parent.id)
                        .map_err(storage_error)?;
                let mut runtime: HashMap<_, _> = global_child_agent_coordinator()
                    .snapshots(&parent.id, &[])
                    .map_err(storage_error)?
                    .into_iter()
                    .map(|task| (task.child_session_id.clone(), task))
                    .collect();

                let mut roster = children
                    .into_iter()
                    .filter(|child| {
                        child.is_agent_tool()
                            && child.parent_id.as_deref() == Some(parent.id.as_str())
                            && in_scope(child, &project_id, scope.directory())
                    })
                    .map(|child| {
                        let live = runtime.remove(&child.id);
                        let stored = if live.is_none() {
                            transcript(scope.tenant(), &project_id, &child.id)?
                        } else {
                            None
                        };
                        Ok(summarize(child, live, stored.as_ref()))
                    })
                    .collect::<Result<Vec<_>, ApiError>>()?;
                let unbound = roster.iter().filter(|summary| summary.agent.is_none());
                let agent_keys = load_scoped_agent_keys(
                    &agent_paths::paths().home,
                    scope.tenant(),
                    &project_id,
                    unbound.map(|summary| summary.session_id.as_str()),
                )
                .map_err(storage_error)?;
                for (summary, agent) in
                    roster.iter_mut().filter(|summary| summary.agent.is_none()).zip(agent_keys)
                {
                    summary.agent = agent;
                }
                Ok(roster)
            })
            .await
            .map_err(storage_error)?
        })
    })
    .await
    .map(Json)
}

pub async fn messages<H: SessionHost>(
    extract::Path((parent_id, child_id)): extract::Path<(String, String)>,
    extract::Query(query): extract::Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<ChatMessage>>, ApiError> {
    let scope = request_scope::<H>(&parent_id, &query, &headers).await?;
    H::with_tenant_instance(scope.tenant().clone(), scope_directory(&scope), move || {
        Box::pin(async move {
            let project_id = project_id()?;
            agent_database::run_isolated(move || {
                let parent = scoped_info(&scope, &project_id, &parent_id)?;
                if !is_descendant(&parent, &child_id, |id| scoped_info(&scope, &project_id, id))? {
                    return Err(ApiError::not_found("subagent not found for this session"));
                }
                let messages = transcript(scope.tenant(), &project_id, &child_id)?
                    .map(|session| session.messages)
                    .unwrap_or_default();
                Ok(messages)
            })
            .await
            .map_err(storage_error)?
        })
    })
    .await
    .map(Json)
}

async fn request_scope<H: SessionHost>(
    parent_id: &str,
    query: &InstanceQuery,
    headers: &HeaderMap,
) -> Result<SessionScope, ApiError> {
    let tenant = H::current_tenant_scope();
    let directory = if has_explicit_directory(query, headers) {
        H::resolve_directory(query, headers)
    } else {
        H::with_tenant_scope(tenant.clone(), H::get_any(parent_id))
            .await
            .map_err(session_api_error)?
            .directory
    };
    SessionScope::new(tenant, directory).map_err(lifecycle_api_error)
}

fn scope_directory(scope: &SessionScope) -> String {
    scope.directory().to_string_lossy().into_owned()
}

fn project_id() -> Result<String, ApiError> {
    instance::project()
        .map(|project| project.id)
        .ok_or_else(|| ApiError::bad_request("session project scope is required"))
}

fn scoped_info(scope: &SessionScope, project_id: &str, id: &str) -> Result<Info, ApiError> {
    ui_store::load_agent_session_strict(scope.tenant(), project_id, id)
        .map_err(storage_error)?
        .filter(|info| in_scope(info, project_id, scope.directory()))
        .ok_or_else(|| ApiError::not_found("session not found in this workspace"))
}

fn in_scope(info: &Info, project_id: &str, directory: &Path) -> bool {
    info.project_id == project_id
        && (Path::new(&info.directory) == directory
            || std::fs::canonicalize(&info.directory).is_ok_and(|path| path == directory))
}

fn is_descendant(
    parent: &Info,
    child_id: &str,
    mut load: impl FnMut(&str) -> Result<Info, ApiError>,
) -> Result<bool, ApiError> {
    let mut current = child_id.to_owned();
    let mut visited = HashSet::new();
    for _ in 0..MAX_ANCESTRY_DEPTH {
        if current == parent.id || !visited.insert(current.clone()) {
            return Ok(false);
        }
        let child = load(&current)?;
        if !child.is_agent_tool() {
            return Ok(false);
        }
        let Some(ancestor) = child.parent_id else { return Ok(false) };
        if ancestor == parent.id {
            return Ok(true);
        }
        current = ancestor;
    }
    Ok(false)
}

fn transcript(
    tenant: &TenantScope,
    project_id: &str,
    id: &str,
) -> Result<Option<ChatSession>, ApiError> {
    ui_store::load_session_scoped_for_tenant_fallible(tenant, id, Some(project_id))
        .map_err(storage_error)
}

fn summarize(
    child: Info,
    live: Option<ChildAgentTaskSnapshot>,
    stored: Option<&ChatSession>,
) -> GatewaySubagentSummary {
    let published = !child.is_first_response_pending();
    let mut summary = GatewaySubagentSummary {
        session_id: child.id,
        title: child.title,
        agent: None,
        task: None,
        status: GatewaySubagentStatus::Unknown,
        created_at_ms: child.time.created,
        updated_at_ms: child.time.updated,
        started_at_ms: None,
        finished_at_ms: None,
    };

    if let Some(live) = live {
        summary.agent = Some(live.agent);
        summary.task = Some(task_summary(live.task.trim()));
        summary.status = match live.state {
            ChildAgentTaskState::Queued => GatewaySubagentStatus::Queued,
            ChildAgentTaskState::Running => GatewaySubagentStatus::Running,
            ChildAgentTaskState::Succeeded => GatewaySubagentStatus::Succeeded,
            ChildAgentTaskState::Failed => GatewaySubagentStatus::Failed,
            ChildAgentTaskState::Cancelled => GatewaySubagentStatus::Cancelled,
        };
        summary.updated_at_ms = summary.updated_at_ms.max(live.updated_ms);
        summary.started_at_ms = live.started_ms;
        summary.finished_at_ms = live.state.is_terminal().then_some(live.updated_ms);
    } else if let Some(stored) = stored {
        apply_stored_state(&mut summary, published, stored);
    }
    summary
}

fn apply_stored_state(
    summary: &mut GatewaySubagentSummary,
    published: bool,
    session: &ChatSession,
) {
    summary.updated_at_ms = summary.updated_at_ms.max(session.updated_ms);
    summary.task = session
        .messages
        .iter()
        .rfind(|message| message.role == ChatRole::User)
        .map(|message| task_summary(message.content.trim()))
        .filter(|task| !task.is_empty());
    let Some((position, assistant)) = session
        .messages
        .iter()
        .enumerate()
        .next_back()
        .filter(|(_, message)| message.role == ChatRole::Assistant)
    else {
        return;
    };
    if let Some(timing) = &assistant.processing_timing {
        summary.started_at_ms = Some(timing.started_ms);
        summary.finished_at_ms = timing.completed_ms;
    }
    let finish_reason = session
        .message_ids
        .get(position)
        .and_then(|id| id.as_deref())
        .and_then(|id| session.steps.iter().rfind(|step| step.turn_id.as_deref() == Some(id)))
        .and_then(|step| step.finish_reason.as_deref());
    summary.status = match finish_reason {
        Some(COLLECTED_CHILD_SUCCEEDED) => GatewaySubagentStatus::Succeeded,
        Some("cancelled") => GatewaySubagentStatus::Cancelled,
        Some(
            "error" | "content_filter" | "refusal" | "max_turn_requests" | "length" | "max_tokens",
        ) => GatewaySubagentStatus::Failed,
        reason
            if published
                && summary.finished_at_ms.is_some()
                && (reason.is_some() || session.messages.len() == 2)
                && is_successful_finish_reason(reason)
                && !child_agent_handoff_from_output(&assistant.content).is_empty() =>
        {
            GatewaySubagentStatus::Succeeded
        }
        _ => GatewaySubagentStatus::Unknown,
    };
}

fn storage_error(error: anyhow::Error) -> ApiError {
    ApiError::internal(error.to_string())
}

#[cfg(test)]
#[path = "subagents_tests.rs"]
mod tests;
