//! Tenant-scoped access to child conversations and native AgentTool live controls.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use agent_project::instance;
use axum::{Json, extract, http::{HeaderMap, StatusCode}, response::{IntoResponse, Response}};
use gateway_instance::host::InstanceQuery;
use gateway_types::ApiError;
use session_engine::binding_store::load_scoped_agent_keys;
use session_engine::child_agent::{
    coordinator::{MAX_FOLLOWUP_BYTES, PendingFollowupMessage, global_child_agent_coordinator},
    run::{child_agent_handoff_from_output, task_summary},
};
use session_engine::runtime::is_successful_finish_reason;
use session_info::Info;
use session_port::SessionScope;
use session_port::child_agent::{ChildAgentTaskSnapshot, ChildAgentTaskState};
use session_store::ui_store;
use session_ui_types::{
    ChatMessage, ChatRole, ChatSession, PLAN_RUN_PLANNING_SUCCEEDED, SessionMessageRecord,
};
use vw_api_session::session::{
    GatewaySubagentFollowupBody, GatewaySubagentInterruptBody, GatewaySubagentStatus,
    GatewaySubagentSummary,
};
use vw_api_transport::TenantScope;

use crate::session_host::SessionHost;
use crate::shared::{has_explicit_directory, lifecycle_api_error, session_api_error};
use crate::stream::COLLECTED_CHILD_SUCCEEDED;

const MAX_ANCESTRY_DEPTH: usize = 128;

#[derive(Clone, Copy)]
enum SubagentAccess {
    Conversation,
    AgentTool,
}

impl SubagentAccess {
    fn accepts(self, child: &Info) -> bool {
        child.is_agent_tool() || matches!(self, Self::Conversation) && child.is_plan_run()
    }
}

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
                        SubagentAccess::Conversation.accepts(child)
                            && child.parent_id.as_deref() == Some(parent.id.as_str())
                            && in_scope(child, &project_id, scope.directory())
                    })
                    .map(|child| {
                        let live = runtime.remove(&child.id);
                        summarize_in_scope(&scope, &project_id, &parent.id, &child, live)
                    })
                    .collect::<Result<Vec<_>, ApiError>>()?;
                recover_planning_completions(&scope, &project_id, &parent.id, &mut roster)?;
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

pub async fn get<H: SessionHost>(
    extract::Path((parent_id, child_id)): extract::Path<(String, String)>,
    extract::Query(query): extract::Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<GatewaySubagentSummary>, ApiError> {
    with_subagent::<H, _>(parent_id, child_id, query, headers, SubagentAccess::Conversation, |scope, project, parent, child| {
        let live = global_child_agent_coordinator().snapshot(parent, &child.id);
        let mut summary = summarize_in_scope(scope, project, parent, child, live)?;
        recover_planning_completions(scope, project, parent, std::slice::from_mut(&mut summary))?;
        if summary.agent.is_none() {
            summary.agent = load_scoped_agent_keys(
                &agent_paths::paths().home,
                scope.tenant(),
                project,
                std::iter::once(child.id.as_str()),
            )
            .map_err(storage_error)?
            .pop()
            .flatten();
        }
        Ok(summary)
    })
    .await
}

pub async fn messages<H: SessionHost>(
    extract::Path((parent_id, child_id)): extract::Path<(String, String)>,
    extract::Query(query): extract::Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<ChatMessage>>, ApiError> {
    with_subagent::<H, _>(parent_id, child_id, query, headers, SubagentAccess::Conversation, |scope, project, parent, child| {
        // Capture the live previews before reading storage so a concurrent commit
        // can be matched by ID or still shown from this snapshot.
        let pending = global_child_agent_coordinator().pending_followup_messages(parent, &child.id);
        let stored = transcript(scope.tenant(), project, &child.id)?;
        Ok(transcript_with_pending(stored, &pending).map(|record| record.message).collect())
    })
    .await
}

fn transcript_with_pending(
    stored: Option<ChatSession>,
    pending: &[Arc<PendingFollowupMessage>],
) -> impl Iterator<Item = SessionMessageRecord> {
    let (messages, ids) =
        stored.map(|session| (session.messages, session.message_ids)).unwrap_or_default();
    let pending = pending.iter().filter(|message| !message.is_in_history(&ids)).map(|message| {
        (ChatMessage {
            role: ChatRole::User, content: message.prompt().to_owned(), model: None,
            think_timing: Vec::new(), processing_timing: None,
        }, Some(message.preview_id().to_owned()))
    }).collect::<Vec<_>>();
    messages.into_iter().zip(ids.into_iter().chain(std::iter::repeat(None)))
        .chain(pending).enumerate().map(|(index, (message, message_id))| {
            SessionMessageRecord { seq_no: index as u64, message_id, message }
        })
}

pub async fn history<H: SessionHost>(
    extract::Path((parent_id, child_id)): extract::Path<(String, String)>,
    extract::Query(query): extract::Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<SessionMessageRecord>>, ApiError> {
    with_subagent::<H, _>(parent_id, child_id, query, headers, SubagentAccess::Conversation, |scope, project, parent, child| {
        let pending = global_child_agent_coordinator().pending_followup_messages(parent, &child.id);
        let stored = transcript(scope.tenant(), project, &child.id)?;
        Ok(transcript_with_pending(stored, &pending).collect())
    }).await
}

#[derive(serde::Deserialize)]
pub struct SubagentStreamQuery {
    #[serde(flatten)]
    instance: InstanceQuery,
    turn: u64,
    stream: Option<String>,
    #[serde(default)]
    after: u64,
}

pub async fn stream<H: SessionHost>(
    extract::Path((parent_id, child_id)): extract::Path<(String, String)>,
    extract::Query(query): extract::Query<SubagentStreamQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let SubagentStreamQuery { instance, turn, stream, after } = query;
    let Json(subscription) = with_subagent::<H, _>(parent_id, child_id, instance, headers, SubagentAccess::AgentTool, move |scope, _, _, child| {
        Ok(gateway_resumable_stream::global_stream_store().subscribe_subagent_chat(
            scope.tenant(), &child.id, turn, stream.as_deref(), after,
        ))
    }).await?;
    Ok(subscription.map(gateway_resumable_stream::sse_response)
        .unwrap_or_else(|| StatusCode::NO_CONTENT.into_response()))
}

pub async fn followup<H: SessionHost>(
    extract::Path((parent_id, child_id)): extract::Path<(String, String)>,
    extract::Query(query): extract::Query<InstanceQuery>,
    headers: HeaderMap,
    Json(body): Json<GatewaySubagentFollowupBody>,
) -> Result<Json<()>, ApiError> {
    if body.prompt.trim().is_empty() || body.prompt.len() > MAX_FOLLOWUP_BYTES {
        return Err(ApiError::bad_request(format!(
            "subagent follow-up must contain 1..{MAX_FOLLOWUP_BYTES} bytes"
        )));
    }
    let followup = H::child_followup(body.prompt);
    with_subagent::<H, _>(parent_id, child_id, query, headers, SubagentAccess::AgentTool, move |_, _, parent, child| {
        global_child_agent_coordinator()
            .followup_task(parent, &child.id, followup)
            .map_err(|_| ApiError::conflict("subagent runtime cannot accept a follow-up"))
    })
    .await
}

pub async fn interrupt<H: SessionHost>(
    extract::Path((parent_id, child_id)): extract::Path<(String, String)>,
    extract::Query(query): extract::Query<InstanceQuery>,
    headers: HeaderMap,
    Json(body): Json<GatewaySubagentInterruptBody>,
) -> Result<Json<()>, ApiError> {
    with_subagent::<H, _>(parent_id, child_id, query, headers, SubagentAccess::AgentTool, move |_, _, parent, child| {
        let stopped = global_child_agent_coordinator()
            .interrupt_turn(parent, &child.id, body.turn)
            .map_err(|_| ApiError::conflict("subagent turn cannot be interrupted"))?;
        if !stopped {
            return Err(ApiError::conflict("subagent turn is no longer active"));
        }
        Ok(())
    })
    .await
}

async fn with_subagent<H: SessionHost, T: Send + 'static>(
    parent_id: String,
    child_id: String,
    query: InstanceQuery,
    headers: HeaderMap,
    access: SubagentAccess,
    action: impl FnOnce(&SessionScope, &str, &str, &Info) -> Result<T, ApiError> + Send + 'static,
) -> Result<Json<T>, ApiError> {
    let scope = request_scope::<H>(&parent_id, &query, &headers).await?;
    H::with_tenant_instance(scope.tenant().clone(), scope_directory(&scope), move || {
        Box::pin(async move {
            let project_id = project_id()?;
            agent_database::run_isolated(move || {
                let parent = scoped_info(&scope, &project_id, &parent_id)?;
                let child = resolve_descendant(&parent, &child_id, access, |id| {
                    scoped_info(&scope, &project_id, id)
                })?
                .ok_or_else(|| ApiError::not_found("subagent not found for this session"))?;
                let immediate_parent = child
                    .parent_id
                    .as_deref()
                    .ok_or_else(|| ApiError::not_found("subagent parent not found"))?;
                action(&scope, &project_id, immediate_parent, &child)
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

fn resolve_descendant(
    parent: &Info,
    child_id: &str,
    access: SubagentAccess,
    mut load: impl FnMut(&str) -> Result<Info, ApiError>,
) -> Result<Option<Info>, ApiError> {
    if child_id == parent.id {
        return Ok(None);
    }
    let child = load(child_id)?;
    if !access.accepts(&child) {
        return Ok(None);
    }
    let mut current_parent = child.parent_id.clone();
    let mut visited = HashSet::from([child.id.clone()]);
    for _ in 0..MAX_ANCESTRY_DEPTH {
        let Some(current) = current_parent else { return Ok(None) };
        if current == parent.id {
            return Ok(Some(child));
        }
        if !visited.insert(current.clone()) {
            return Ok(None);
        }
        let ancestor = load(&current)?;
        if !ancestor.is_agent_tool() {
            return Ok(None);
        }
        current_parent = ancestor.parent_id;
    }
    Ok(None)
}

fn transcript(
    tenant: &TenantScope,
    project_id: &str,
    id: &str,
) -> Result<Option<ChatSession>, ApiError> {
    ui_store::load_session_scoped_for_tenant_fallible(tenant, id, Some(project_id))
        .map_err(storage_error)
}

fn recover_planning_completions(
    scope: &SessionScope,
    project: &str,
    parent: &str,
    rows: &mut [GatewaySubagentSummary],
) -> Result<(), ApiError> {
    let mut unresolved = rows
        .iter_mut()
        .filter(|row| {
            row.plan_run
                && row.status == GatewaySubagentStatus::Unknown
                && row.session_id.ends_with("-plan")
        })
        .map(|row| (row.session_id.clone(), row))
        .collect::<HashMap<_, _>>();
    if !unresolved.is_empty()
        && let Some(parent) = transcript(scope.tenant(), project, parent)?
    {
        for id in completed_planning_sessions(&parent.messages) {
            if let Some(row) = unresolved.remove(&id) {
                row.status = GatewaySubagentStatus::Succeeded;
                row.initializing = false;
            }
            if unresolved.is_empty() {
                break;
            }
        }
    }
    Ok(())
}

fn completed_planning_sessions(messages: &[ChatMessage]) -> impl Iterator<Item = String> + '_ {
    messages
        .iter()
        .rev()
        .filter(|message| matches!(message.role, ChatRole::Assistant | ChatRole::Tool))
        .flat_map(|message| message.content.lines().zip(message.content.lines().skip(1)))
        .filter(|(header, body)| header.trim() == "tool workflow_node" && body.contains("plan_created"))
        .filter_map(|(_, body)| {
            let event = serde_json::from_str::<serde_json::Value>(body).ok()?;
            let metadata = event.get("metadata")?;
            let session = metadata.get("session_id")?.as_str()?;
            let task = metadata.get("task_id")?.as_str()?;
            (event.get("status")?.as_str()? == "completed"
                && event.get("tool_call_id")?.as_str()? == format!("plan-run-{task}-planning")
                && metadata.get("plan_run")?.as_bool()?
                && metadata.get("event_type")?.as_str()? == "plan_created")
                .then(|| session.to_owned())
        })
}

fn summarize_in_scope(
    scope: &SessionScope,
    project: &str,
    parent: &str,
    child: &Info,
    live: Option<ChildAgentTaskSnapshot>,
) -> Result<GatewaySubagentSummary, ApiError> {
    let live = if child.is_plan_run() {
        // The plan's coordinator root is its planning session. In the UI, both
        // sessions belong to the originating chat and must share its scope.
        global_child_agent_coordinator().scoped_child_snapshot(&child.id).filter(|task| {
            scoped_info(scope, project, &task.parent_session_id).is_ok_and(|planning| {
                planning.is_plan_run() && planning.parent_id.as_deref() == Some(parent)
            })
        })
    } else {
        live
    };
    let stored =
        if live.is_none() { transcript(scope.tenant(), project, &child.id)? } else { None };
    let mut summary = summarize(child, live, stored.as_ref());
    if !summary.plan_run
        && let Some((turn, can_followup, can_interrupt)) =
        global_child_agent_coordinator().interaction(parent, &child.id)
        && summary.turn == Some(turn)
    {
        summary.can_followup = can_followup;
        summary.can_interrupt = can_interrupt;
    }
    Ok(summary)
}

fn summarize(
    child: &Info,
    live: Option<ChildAgentTaskSnapshot>,
    stored: Option<&ChatSession>,
) -> GatewaySubagentSummary {
    let published = !child.is_first_response_pending();
    let mut summary = GatewaySubagentSummary {
        session_id: child.id.clone(),
        plan_run: child.is_plan_run(),
        title: child.title.clone(),
        agent: None,
        task: None,
        status: GatewaySubagentStatus::Unknown,
        initializing: live.is_none()
            && !published
            && stored.is_none_or(|chat| {
                chat.steps.is_empty()
                    && chat.calls.is_empty()
                    && chat.messages.iter().all(|message| message.role == ChatRole::User)
            }),
        created_at_ms: child.time.created,
        updated_at_ms: child.time.updated,
        started_at_ms: None,
        finished_at_ms: None,
        turn: None,
        can_followup: false,
        can_interrupt: false,
    };

    if let Some(live) = live {
        summary.turn = (!summary.plan_run).then_some(live.turn);
        summary.agent = Some(live.agent);
        summary.task = Some(task_summary(live.task.trim()));
        if summary.plan_run && summary.title.is_empty() {
            summary.title = live.task;
        }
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
    if summary.plan_run
        && let Some(step) = session.steps.iter().rev().find(|step| {
            step.finish_reason.as_deref() == Some(PLAN_RUN_PLANNING_SUCCEEDED)
                && step.finished_ms.is_some()
        })
    {
        summary.status = GatewaySubagentStatus::Succeeded;
        summary.started_at_ms = Some(step.started_ms);
        summary.finished_at_ms = step.finished_ms;
        return;
    }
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
