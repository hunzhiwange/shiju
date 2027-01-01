use std::collections::HashMap;

use axum::Json;
use axum::extract::Path;
use axum::extract::Query;
use axum::extract::State;
use axum::http::HeaderMap;
use vw_api_session::session::{
    GatewaySessionChangeSummary, GatewaySessionChangeDetails, GatewaySessionChangeDetailQuery,
    GatewaySessionDiffQuery, GatewaySessionForkBody, GatewaySessionForkTarget,
    GatewaySessionPatchBody, GatewaySessionResetBody, GatewaySessionSummarizeBody,
    GatewaySessionTitleGenerateBody, GatewaySessionTitleGenerateResponse,
    GatewaySessionTodoPutBody,
};

use super::shared::{
    UiSessionCreateBody, UiSessionListQuery, has_explicit_directory, lifecycle_api_error,
    session_api_error,
};
use gateway_types::ApiError;
use gateway_instance::host::InstanceQuery;
use agent_project::{self as project, instance};
use snapshot_types as snapshot;
use session_port::{CreateSessionInput, SessionScope};
use crate::session_host::{SessionHost, PreparedTurnFork};
use session_info as session;
use session_engine::message;

pub fn task_session_summary_needs_refresh(session: &session::Info) -> bool {
    if !session.id.starts_with("task-board-") {
        return false;
    }

    session.summary.as_ref().is_none_or(|summary| {
        summary.files == 0 && summary.additions == 0 && summary.deletions == 0
    })
}

async fn refresh_task_session_summaries(
    sessions: &mut [session::Info],
    refresh: impl AsyncFn(&str) -> Result<session::Summary, String>,
) {
    for session in sessions.iter_mut().filter(|session| task_session_summary_needs_refresh(session))
    {
        if let Ok(summary) = refresh(&session.id).await
            && (summary.files > 0 || session.summary.is_none())
        {
            session.summary = Some(summary);
        }
    }
}

pub async fn ui_session_list<H: SessionHost>(
    Query(query): Query<UiSessionListQuery>,
    _headers: HeaderMap,
) -> Result<Json<Vec<session::Info>>, ApiError> {
    let tenant = H::current_tenant_scope();
    let UiSessionListQuery { directory, project_id, roots, start, search, limit } = query;
    let directory = directory.filter(|d| !d.trim().is_empty());
    let term = search.map(|s| s.to_ascii_lowercase());
    let limit = limit.unwrap_or(usize::MAX);

    let scoped_project_id = if let Some(project_id) = project_id {
        if project_id.as_ref().trim().is_empty() {
            return Err(ApiError::bad_request("projectID cannot be blank"));
        }
        Some(project_id.0)
    } else {
        directory
            .as_deref()
            .and_then(|dir| H::resolve_scope(&tenant, Some(dir), None))
    };

    if limit == 0 {
        return Ok(Json(Vec::new()));
    }

    let raw_sessions = if let Some(project_id) = scoped_project_id {
        H::with_tenant_scope(tenant, H::list_for_project(project_id)).await
    } else {
        H::with_tenant_scope(tenant, H::list_all()).await
    }
    .map_err(|e| ApiError::bad_request(e.to_string()))?;

    let mut sessions = raw_sessions
        .into_iter()
        .filter(|s| directory.as_deref().is_none_or(|dir| s.directory == dir))
        .filter(|s| roots != Some(true) || s.parent_id.is_none())
        .filter(|s| start.is_none_or(|min_updated| s.time.updated >= min_updated))
        .filter(|s| term.as_deref().is_none_or(|needle| s.title.to_ascii_lowercase().contains(needle)))
        .take(limit)
        .collect::<Vec<_>>();

    refresh_task_session_summaries(&mut sessions, async |id| H::refresh_summary(id).await).await;
    Ok(Json(sessions))
}

pub async fn ui_session_status<H: SessionHost>(
    Query(query): Query<InstanceQuery>,
    _headers: HeaderMap,
) -> Result<Json<HashMap<String, session_port::SessionStatus>>, ApiError> {
    let tenant = H::current_tenant_scope();
    let directory = query.directory.filter(|d| !d.trim().is_empty());

    let session_ids = H::list_status_session_ids(tenant, directory)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;

    let mut map = H::status_list();
    for session_id in session_ids {
        map.entry(session_id).or_insert(session_port::SessionStatus::Idle);
    }

    Ok(Json(map))
}

pub async fn ui_session_get<H: SessionHost>(
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<session::Info>, ApiError> {
    let tenant = H::current_tenant_scope();
    if has_explicit_directory(&query, &headers) {
        let dir = H::resolve_directory(&query, &headers);
        let scope = SessionScope::new(tenant, dir).map_err(lifecycle_api_error)?;
        let snapshot = H::load_session(scope, &session_id).await.map_err(lifecycle_api_error)?;
        return Ok(Json(snapshot.info));
    }

    let session = H::with_tenant_scope(tenant, H::get_any(&session_id))
        .await
        .map_err(session_api_error)?;
    Ok(Json(session))
}

pub async fn session_full_access_put<H: SessionHost>(
    path: Path<String>,
    query: Query<InstanceQuery>,
    headers: HeaderMap,
    Json(full_access): Json<bool>,
) -> Result<Json<bool>, ApiError> {
    let Json(session) = ui_session_get::<H>(path, query, headers).await?;
    H::resolve_full_access(
        &session.project_id,
        &session.id,
        Some(full_access),
        false,
    )
    .await
    .map(Json)
    .map_err(|error| ApiError::internal(error.to_string()))
}

pub async fn ui_session_create<H: SessionHost>(
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(body): Json<Option<UiSessionCreateBody>>,
) -> Result<Json<session::Info>, ApiError> {
    let tenant = H::current_tenant_scope();
    let dir = H::resolve_directory(&query, &headers);
    let body =
        body.unwrap_or(UiSessionCreateBody { session: Default::default(), permission: None });
    let UiSessionCreateBody { session, permission } = body;
    let vw_api_session::session::GatewaySessionCreateBody { parent_id, title } = session;

    let scope = SessionScope::new(tenant, dir).map_err(lifecycle_api_error)?;
    let title = title.filter(|title| !title.trim().is_empty());
    let named = title.is_some();
    let input = CreateSessionInput { scope, parent_id, title, permission };
    let created = if named {
        H::create_session(input).await
    } else {
        H::reserve_session(input).await
    }
    .map_err(lifecycle_api_error)?;
    Ok(Json(created.info))
}

pub async fn ui_session_patch<H: SessionHost>(
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(body): Json<GatewaySessionPatchBody>,
) -> Result<Json<session::Info>, ApiError> {
    let tenant = H::current_tenant_scope();
    let title = body.title.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let target_directory =
        body.directory.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let archived = body.time.and_then(|time| time.archived);

    if let Some(target_dir) = target_directory {
        let (target_project, _) = project::from_directory(&tenant, &target_dir)
            .await
            .map_err(|error| ApiError::bad_request(error.to_string()))?;
        let mut moved = H::with_tenant_scope(
            tenant.clone(),
            H::move_to_project(&session_id, &target_project.id, &target_dir),
        )
        .await
        .map_err(session_api_error)?;
        if title.is_some() || archived.is_some() {
            let update_fn = move |session: &mut session::Info| {
                if let Some(title) = title.clone() {
                    session.title = title;
                }
                if let Some(archived) = archived {
                    session.time.archived = (archived != 0).then_some(archived);
                }
            };
            moved = H::with_tenant_scope(tenant, H::update_any(&session_id, update_fn))
                .await
                .map_err(session_api_error)?;
        }
        return Ok(Json(moved));
    }

    let update_fn = move |session: &mut session::Info| {
        if let Some(title) = title.clone() {
            session.title = title;
        }
        if let Some(archived) = archived {
            if archived == 0 {
                session.time.archived = None;
            } else {
                session.time.archived = Some(archived);
            }
        }
    };

    let updated = if has_explicit_directory(&query, &headers) {
        let dir = H::resolve_directory(&query, &headers);
        H::with_tenant_instance(tenant, dir, move || {
            Box::pin(async move {
                H::update(&session_id, update_fn)
                    .await
                    .map_err(session_api_error)
            })
        })
        .await?
    } else {
        H::with_tenant_scope(
            tenant,
            H::update_any(&session_id, update_fn),
        )
        .await
        .map_err(session_api_error)?
    };

    Ok(Json(updated))
}

pub async fn ui_session_delete<H: SessionHost>(
    State(state): State<H::State>,
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<bool>, ApiError> {
    let tenant = H::current_tenant_scope();
    if has_explicit_directory(&query, &headers) {
        let dir = H::resolve_directory(&query, &headers);
        let session_id_for_remove = session_id.clone();
        H::with_tenant_instance(tenant, dir, move || {
            Box::pin(async move {
                H::remove(&session_id_for_remove)
                    .await
                    .map_err(session_api_error)?;
                Ok(())
            })
        })
        .await?;
    } else {
        H::with_tenant_scope(tenant, H::remove_any(&session_id))
            .await
            .map_err(session_api_error)?;
    }

    H::invalidate_engine(&state, &session_id).await;

    Ok(Json(true))
}

pub async fn session_children<H: SessionHost>(
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<session::Info>>, ApiError> {
    let tenant = H::current_tenant_scope();
    let dir = H::resolve_directory(&query, &headers);
    let children = H::with_tenant_instance(tenant, dir, move || {
        Box::pin(async move {
            H::children(&session_id)
                .await
                .map_err(|e| ApiError::bad_request(e.to_string()))
        })
    })
    .await?;
    Ok(Json(children))
}

pub async fn session_todo_get<H: crate::message_host::MessageHost>(
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<vw_api_session::session::GatewaySessionTodoItem>>, ApiError> {
    let tenant = H::current_tenant_scope();
    let dir = H::resolve_directory(&query, &headers);
    let todos = H::with_tenant_instance(tenant, dir, move || {
        Box::pin(async move { Ok(session_engine::todo::get(&session_id).await) })
    })
    .await?;
    Ok(Json(todos))
}

pub async fn session_todo_put<H: crate::message_host::MessageHost>(
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(body): Json<GatewaySessionTodoPutBody>,
) -> Result<Json<bool>, ApiError> {
    let tenant = H::current_tenant_scope();
    let dir = H::resolve_directory(&query, &headers);
    H::with_tenant_instance(tenant, dir, move || {
        Box::pin(async move {
            session_engine::todo::update(session_engine::todo::UpdateInput { session_id, todos: body.todos })
            .await
            .map_err(|e| ApiError::bad_request(e.to_string()))?;
            Ok(())
        })
    })
    .await?;
    Ok(Json(true))
}

pub async fn session_fork<H: SessionHost>(
    State(state): State<H::State>,
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(body): Json<Option<GatewaySessionForkBody>>,
) -> Result<Json<session::Info>, ApiError> {
    let tenant = H::current_tenant_scope();
    let dir = H::resolve_directory(&query, &headers);
    let body = body.unwrap_or_default();
    if let Some(boundary) = body.before_turn_id {
        if body.message_id.is_some() {
            return Err(ApiError::bad_request("beforeTurnId and messageID are mutually exclusive"));
        }
        if boundary.trim().is_empty() {
            return Err(ApiError::bad_request("beforeTurnId must be a persisted user message ID"));
        }
        let directory = has_explicit_directory(&query, &headers).then_some(dir);
        let target = body.target.unwrap_or(GatewaySessionForkTarget::SameDirectory);
        let result = tokio::spawn(H::with_tenant_scope(
            tenant.clone(),
            fork_before_turn::<H>(tenant, directory, session_id, boundary, target),
        ))
        .await
        .map_err(|error| ApiError::internal(error.to_string()))??;
        return Ok(Json(result));
    }
    if let Some(GatewaySessionForkTarget::Worktree { name }) = body.target {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = name;
            return Err(ApiError::bad_request("worktree targets are unavailable on WASM"));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let source_dir = if has_explicit_directory(&query, &headers) {
                dir
            } else {
                H::with_tenant_scope(tenant.clone(), H::get_any(&session_id))
                    .await
                    .map_err(session_api_error)?
                    .directory
            };
            let checkout = H::with_tenant_instance(tenant.clone(), source_dir, move || {
                Box::pin(async move {
                    H::create_checkout(name.as_deref())
                        .await
                        .map_err(ApiError::bad_request)
                })
            })
            .await?;
            let checkout_dir = checkout.directory;
            let session_id_for_fork = session_id.clone();
            let message_id = body.message_id;
            let fork_res =
                H::with_tenant_instance(tenant, checkout_dir.clone(), move || {
                    Box::pin(async move {
                        H::fork(&session_id_for_fork, message_id.as_deref())
                            .await
                            .map_err(|e| ApiError::bad_request(e.to_string()))
                    })
                })
                .await;
            let result = match fork_res {
                Ok(info) => info,
                Err(err) => {
                    if let Err(cleanup_err) = H::remove_checkout(checkout_dir).await {
                        tracing::warn!(
                            %cleanup_err,
                            "failed to remove worktree after full-session fork failure"
                        );
                    }
                    return Err(err);
                }
            };
            H::fork_engine(&state, &session_id, &result.id)
                .await
                .map_err(|e| ApiError::bad_request(e.to_string()))?;
            return Ok(Json(result));
        }
    }
    let session_id_for_fork = session_id.clone();

    let result = H::with_tenant_instance(tenant, dir, move || {
        Box::pin(async move {
            H::fork(&session_id_for_fork, body.message_id.as_deref())
                .await
                .map_err(|e| ApiError::bad_request(e.to_string()))
        })
    })
    .await?;

    H::fork_engine(&state, &session_id, &result.id)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(Json(result))
}

pub async fn session_reset<H: SessionHost>(
    State(state): State<H::State>,
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(body): Json<GatewaySessionResetBody>,
) -> Result<Json<session::Info>, ApiError> {
    let tenant = H::current_tenant_scope();
    let dir = H::resolve_directory(&query, &headers);
    let result = tokio::spawn(async move {
        H::with_tenant_instance(tenant.clone(), dir, move || {
            Box::pin(async move {
                let project_id = instance::project()
                    .ok_or_else(|| ApiError::internal("session reset is missing project context"))?
                    .id;
                let _prompt = message::lock_stream_prompt(&tenant, &project_id, &session_id).await;
                let info = H::get(&session_id)
                    .await
                    .map_err(|error| ApiError::bad_request(error.to_string()))?;
                let target = body.message_id;
                let canonical_id = session_id.clone();
                let canonical_target = target.clone();
                let updated_ms = agent_database::run_isolated(move || -> Result<Option<u64>, ApiError> {
                    let scope = Some(project_id.as_str());
                    let Some(session) =
                        session_store::ui_store::load_session_scoped_for_tenant_fallible(
                            &tenant, &canonical_id, scope,
                        )
                        .map_err(|error| ApiError::internal(error.to_string()))?
                    else {
                        return Ok(None);
                    };
                    if session.messages.is_empty() {
                        return Ok(None);
                    }
                    let boundary = session.message_ids.iter().rposition(|id| {
                        id.as_deref() == Some(canonical_target.as_str())
                    })
                    .ok_or_else(|| ApiError::not_found("session reset message not found"))?;
                    let updated_ms = session_engine::processor_clock::now_ms()
                        .max(session.updated_ms.saturating_add(1));
                    let delta = session_ui_types::SessionMessageDelta {
                        session_id: canonical_id,
                        expected_updated_ms: session.updated_ms,
                        updated_ms,
                        upserts: Vec::new(),
                        truncate_after: Some(boundary as u64),
                    };
                    session_store::ui_store::apply_session_message_delta_scoped_for_tenant(
                        &tenant, &delta, scope,
                    )
                    .map_err(super::ui_ops::session_message_delta_api_error)?;
                    Ok(Some(updated_ms))
                })
                .await
                .map_err(|error| ApiError::internal(error.to_string()))??;

                let cleanup = H::cleanup_after_message(&session_id, &target).await;
                H::invalidate_engine(&state, &session_id).await;
                cleanup.map_err(|error| ApiError::internal(error.to_string()))?;
                let mut info = info;
                if let Some(updated_ms) = updated_ms {
                    info.time.updated = updated_ms;
                }
                Ok(info)
            })
        })
        .await
    })
    .await
    .map_err(|error| ApiError::internal(error.to_string()))??;
    Ok(Json(result))
}

async fn scoped_changes<H: SessionHost>(
    session_id: String,
    query: GatewaySessionDiffQuery,
    headers: HeaderMap,
) -> Result<session_engine::summary::Changes, ApiError> {
    if query.message_id.as_deref().is_some_and(|id| {
        id.trim().is_empty() || matches!(id, "." | "..") || id.contains(['/', '\\', '\0'])
    }) {
        return Err(ApiError::bad_request("invalid messageID"));
    }
    let tenant = H::current_tenant_scope();
    let query_dir = InstanceQuery { directory: query.directory };
    let directory = if has_explicit_directory(&query_dir, &headers) {
        H::resolve_directory(&query_dir, &headers)
    } else {
        H::with_tenant_scope(tenant.clone(), H::get_any(&session_id))
            .await
            .map_err(session_api_error)?
            .directory
    };
    let scope = SessionScope::new(tenant.clone(), directory).map_err(lifecycle_api_error)?;
    let directory = scope.directory().to_string_lossy().into_owned();
    H::with_tenant_instance(tenant, directory, move || {
        Box::pin(async move {
            let info = H::get(&session_id).await.map_err(session_api_error)?;
            if info.id != session_id
                || instance::project().is_none_or(|project| project.id != info.project_id)
                || std::fs::canonicalize(&info.directory).ok().as_deref() != Some(scope.directory())
            {
                return Err(ApiError::not_found("session outside requested workspace"));
            }
            session_engine::summary::changes(session_engine::summary::DiffInput {
                session_id,
                message_id: query.message_id,
            })
            .await
            .map_err(|error| match error {
                session_info::Error::Runtime(_) => {
                    ApiError::internal("session change history unavailable")
                }
                session_info::Error::Storage(_) => ApiError::not_found("message unavailable in session"),
                other => session_api_error(other),
            })
        })
    })
    .await
}

pub async fn session_diff<H: SessionHost>(
    Path(session_id): Path<String>,
    Query(query): Query<GatewaySessionDiffQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<snapshot::FileDiff>>, ApiError> {
    Ok(Json(scoped_changes::<H>(session_id, query, headers).await?.legacy_files()))
}

pub async fn session_change_summary<H: SessionHost>(
    Path(session_id): Path<String>,
    Query(query): Query<GatewaySessionDiffQuery>,
    headers: HeaderMap,
) -> Result<Json<GatewaySessionChangeSummary>, ApiError> {
    let data = scoped_changes::<H>(session_id, query, headers).await?.details();
    Ok(Json(GatewaySessionChangeSummary {
        session_id: data.session_id,
        scope: data.scope,
        revision: data.revision,
        coverage: data.coverage,
        files: data.files.into_iter().map(|item| item.file).collect(),
    }))
}

pub async fn session_change_details<H: SessionHost>(
    Path(session_id): Path<String>,
    Query(query): Query<GatewaySessionChangeDetailQuery>,
    headers: HeaderMap,
) -> Result<Json<GatewaySessionChangeDetails>, ApiError> {
    let mut data = scoped_changes::<H>(session_id, query.query, headers).await?.details();
    if let Some(id) = query.file_id {
        if id.trim().is_empty() {
            return Err(ApiError::bad_request("invalid fileID"));
        }
        data.files.retain(|item| item.file.file_id == id);
        if data.files.is_empty() {
            return Err(ApiError::not_found("file outside requested scope"));
        }
    }
    Ok(Json(data))
}

pub async fn session_summarize<H: SessionHost>(
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(body): Json<GatewaySessionSummarizeBody>,
) -> Result<Json<bool>, ApiError> {
    let tenant = H::current_tenant_scope();
    let dir = H::resolve_directory(&query, &headers);
    H::with_tenant_instance(tenant, dir, move || {
        Box::pin(async move {
            let outcome =
                H::process_session(&session_id, &body.message_id, false)
                    .await
                    .map_err(|error| ApiError::bad_request(error.to_string()))?;
            match outcome {
                session_port::CompactionOutcome::Compacted { .. } => Ok(true),
                session_port::CompactionOutcome::NotNeeded { .. } => Ok(false),
                session_port::CompactionOutcome::Failed { error, .. } => {
                    Err(ApiError::bad_request(error))
                }
            }
        })
    })
    .await
    .map(Json)
}

pub async fn session_title_generate<H: SessionHost>(
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(body): Json<GatewaySessionTitleGenerateBody>,
) -> Result<Json<GatewaySessionTitleGenerateResponse>, ApiError> {
    let tenant = H::current_tenant_scope();
    let directory = if has_explicit_directory(&query, &headers) {
        H::resolve_directory(&query, &headers)
    } else {
        H::get_any(&session_id).await.map_err(session_api_error)?.directory
    };
    let scope = SessionScope::new(tenant.clone(), directory).map_err(lifecycle_api_error)?;
    let directory = scope.directory().to_string_lossy().into_owned();
    H::with_tenant_instance(tenant.clone(), directory, move || {
        Box::pin(async move {
            let info = H::get(&session_id).await.map_err(session_api_error)?;
            let recorded_directory = std::fs::canonicalize(&info.directory)
                .map_err(|_| ApiError::not_found("session directory is unavailable"))?;
            if recorded_directory != scope.directory() {
                return Err(ApiError::not_found("session is outside the title directory"));
            }
            if info.is_first_response_pending() {
                return Err(ApiError::conflict("session has no committed first response"));
            }

            if let Some(expected) = body.regenerate_if_title {
                if info.title != expected
                    || info.time.archived.is_some()
                    || !info.is_user_navigable()
                {
                    return Err(ApiError::conflict("session is no longer available for retitling"));
                }
                let id = session_id.clone();
                let page = agent_database::run_isolated(move || {
                    session_store::ui_store::load_session_message_page_scoped_for_tenant(
                        &tenant,
                        &id,
                        Some(&info.project_id),
                        None,
                        32,
                    )
                })
                .await
                .map_err(|error| ApiError::internal(error.to_string()))?
                .map_err(|error| ApiError::internal(error.to_string()))?;
                let mut prompts: Vec<String> = page
                    .records
                    .iter()
                    .rev()
                    .filter(|record| record.message.role == session_ui_types::ChatRole::User)
                    .map(|record| H::first_response_source(&record.message.content))
                    .filter(|prompt| !prompt.is_empty())
                    .take(3)
                    .map(|prompt| prompt.chars().take(66).collect())
                    .collect();
                prompts.reverse();
                let content = if prompts.is_empty() {
                    let history = message::messages(&session_id, None)
                        .await
                        .map_err(|error| ApiError::internal(error.to_string()))?;
                    legacy_successful_title_source::<H>(&history)
                        .ok_or_else(|| ApiError::conflict("session has no usable title source"))?
                } else {
                    prompts.join("\n")
                };
                let title = H::generate_title(
                    session_id.clone(),
                    content,
                    body.preferred_model,
                    body.acp_agent,
                )
                .await
                .map_err(ApiError::bad_request)?;
                if title.trim().is_empty() {
                    return Err(ApiError::conflict("empty generated title"));
                }
                // The lifecycle host reloads metadata under its write lock before this closure.
                let mut applied = false;
                let saved = H::update(&session_id, |current| {
                    if current.title == expected
                        && current.time.archived.is_none()
                        && current.directory == info.directory
                    {
                        current.title = title;
                        applied = true;
                    }
                })
                .await
                .map_err(session_api_error)?;
                if !applied {
                    return Err(ApiError::conflict("session changed while generating title"));
                }
                return Ok(Json(GatewaySessionTitleGenerateResponse { title: saved.title }));
            }

            let committed = agent_database::run_isolated(move || {
                H::has_committed_first_response(&tenant, &info.project_id, &info.id)
                    .map(|committed| committed.then_some(info.title))
            })
            .await
            .map_err(|error| ApiError::internal(error.to_string()))?
            .map_err(|error| ApiError::internal(error.to_string()))?;
            if let Some(title) = committed {
                if title.is_empty() {
                    return Err(ApiError::conflict("the committed session has no generated title"));
                }
                return Ok(Json(GatewaySessionTitleGenerateResponse { title }));
            }

            let history = message::messages(&session_id, None)
                .await
                .map_err(|error| ApiError::internal(error.to_string()))?;
            let content = legacy_successful_title_source::<H>(&history)
                .ok_or_else(|| ApiError::conflict("session has no successful turn with text"))?;
            let title = H::generate_title(
                session_id,
                content,
                body.preferred_model,
                body.acp_agent,
            )
            .await
            .map_err(ApiError::bad_request)?;
            Ok(Json(GatewaySessionTitleGenerateResponse { title }))
        })
    })
    .await
}

pub fn legacy_successful_title_source<H: SessionHost>(history: &[message::WithParts]) -> Option<String> {
    use message::{Info, Part};

    let text = |entry: &message::WithParts| {
        entry.parts.iter().find_map(|part| match part {
            Part::Text(part) if part.synthetic != Some(true) && part.ignored != Some(true) => {
                let text = H::first_response_source(&part.text);
                (!text.is_empty()).then_some(text)
            }
            _ => None,
        })
    };
    history.iter().find_map(|entry| {
        let Info::Assistant(assistant) = &entry.info else { return None };
        if assistant.error.is_some()
            || assistant.time.completed.is_none()
            || !H::is_successful_finish_reason(assistant.finish.as_deref())
        {
            return None;
        }
        text(entry)?;
        history.iter().find_map(|user| match &user.info {
            Info::User(info) if info.id == assistant.parent_id => text(user),
            _ => None,
        })
    })
}

async fn fork_before_turn<H: SessionHost>(
    tenant: vw_api_transport::TenantScope,
    directory: Option<String>,
    session_id: String,
    boundary: String,
    target: GatewaySessionForkTarget,
) -> Result<session::Info, ApiError> {
    let directory = match directory {
        Some(directory) => directory,
        None => {
            H::get_any(&session_id).await.map_err(session_api_error)?.directory
        }
    };
    let (project, worktree) = project::from_directory(&tenant, &directory)
        .await
        .map_err(|error| ApiError::bad_request(error.to_string()))?;
    let context = instance::Context { directory, worktree, project };
    instance::provide_context(context.clone(), async move {
        let fork = H::prepare_fork(&session_id, &boundary)
            .await
            .map_err(|error| ApiError::bad_request(error.to_string()))?;
        match target {
            GatewaySessionForkTarget::SameDirectory => {
                #[cfg(not(target_arch = "wasm32"))]
                H::ensure_ready(fork.source_directory())
                    .map_err(|error| ApiError::conflict(error.to_string()))?;
                let context = instance::Context { directory: fork.source_directory().to_owned(), ..context };
                instance::provide_context(context, fork.persist())
                    .await
                    .map_err(|error| ApiError::internal(error.to_string()))
            }
            GatewaySessionForkTarget::Worktree { name } => {
                #[cfg(target_arch = "wasm32")]
                {
                    let _ = name;
                    Err(ApiError::bad_request("worktree targets are unavailable on WASM"))
                }
                #[cfg(not(target_arch = "wasm32"))]
                {

                    let checkout = H::create_checkout(name.as_deref())
                        .await
                        .map_err(|error| ApiError::bad_request(error.to_string()))?;
                    let result = async {
                        let (project, worktree) = project::from_directory(&tenant, &checkout.directory)
                            .await
                            .map_err(|error| ApiError::internal(error.to_string()))?;
                        let context = instance::Context { directory: worktree.clone(), worktree, project };
                        instance::provide_context(context, fork.persist())
                            .await
                            .map_err(|error| ApiError::internal(error.to_string()))
                    }
                    .await;
                    if result.is_err()
                        && let Err(error) = H::remove_checkout(checkout.directory).await
                    {
                        tracing::warn!(%error, "failed to remove worktree after session fork failure");
                    }
                    result
                }
            }
        }
    })
    .await
}

#[cfg(test)]
#[path = "host_migration_10_tests/summary.rs"]
mod host_migration_10_tests;
