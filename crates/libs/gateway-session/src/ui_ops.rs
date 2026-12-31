use axum::Json;
use axum::extract::Path;
use axum::extract::Query;
use axum::http::HeaderMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use vw_api_session::session::{
    GatewaySessionMessageDeltaResponse, GatewaySessionMessagePage, GatewaySessionMessagePageQuery,
    GatewaySessionScopeBody, GatewaySessionUiSummary,
};

use crate::shared::{has_explicit_directory, lifecycle_api_error};
use crate::ui_host::UiHost;
use gateway_instance::host::InstanceQuery;
use gateway_types::ApiError;

use session_ui_types as ui_models;

#[derive(Debug, Clone, Serialize)]
pub struct SessionStepWithRaw {
    #[serde(flatten)]
    step: ui_models::ChatSessionStep,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    llm_raw: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionWithRaw {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_binding: Option<vw_api_chat_identity::SessionAgentIdentity>,
    pub title: String,
    #[serde(default)]
    pub messages: Vec<ui_models::ChatMessage>,
    #[serde(default)]
    pub message_ids: Vec<Option<String>>,
    #[serde(default)]
    pub calls: Vec<Value>,
    #[serde(default)]
    pub steps: Vec<SessionStepWithRaw>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub llm_raw_step_indices: BTreeSet<u32>,
    #[serde(default)]
    pub created_ms: u64,
    #[serde(default)]
    pub updated_ms: u64,
}

const DEFAULT_MESSAGE_PAGE_LIMIT: usize = 64;
const MAX_MESSAGE_PAGE_LIMIT: usize = 256;

#[derive(Debug, Serialize, Deserialize)]
struct MessageCursor {
    session_id: String,
    platform_id: String,
    company_id: String,
    #[serde(default)]
    user_id: vw_api_transport::UserId,
    scope: String,
    before_seq_no: u64,
}

fn encode_cursor(cursor: &MessageCursor) -> Result<String, ApiError> {
    let bytes =
        serde_json::to_vec(cursor).map_err(|error| ApiError::internal(error.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn decode_cursor(value: &str) -> Result<MessageCursor, ApiError> {
    if !value.len().is_multiple_of(2) || value.is_empty() {
        return Err(ApiError::bad_request("invalid session message cursor"));
    }
    let bytes = (0..value.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&value[index..index + 2], 16))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| ApiError::bad_request("invalid session message cursor"))?;
    serde_json::from_slice(&bytes)
        .map_err(|_| ApiError::bad_request("invalid session message cursor"))
}

pub async fn session_ui_summary<H: UiHost>(
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<GatewaySessionUiSummary>, ApiError> {
    let tenant = H::current_tenant_scope();
    let scope = H::resolve_session_scope_id_for_tenant(
        &tenant,
        Some(&H::resolve_directory(&query, &headers)),
        None,
    )
    .ok_or_else(|| ApiError::bad_request("session project scope is required"))?;
    let id = session_id.clone();
    let binding_scope = scope.clone();
    let meta = agent_database::run_isolated(move || {
        H::load_session_ui_meta_scoped_for_tenant(&tenant, &id, &scope)
    })
    .await
    .map_err(|error| ApiError::internal(error.to_string()))?
    .map_err(|error| ApiError::internal(error.to_string()))?
    .ok_or_else(|| ApiError::not_found(format!("session not found: {session_id}")))?;
    let settings = H::settings(&binding_scope, &session_id)
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;
    Ok(Json(GatewaySessionUiSummary {
        agent_binding: settings.binding.map(|binding| binding.identity()),
        full_access: settings.full_access,
        id: meta.id,
        title: meta.title,
        updated_ms: meta.updated_ms,
        message_count: meta.message_count,
        call_count: meta.call_count,
        last_content: meta.last_content,
    }))
}

pub async fn session_ui_messages<H: UiHost>(
    Path(session_id): Path<String>,
    Query(query): Query<GatewaySessionMessagePageQuery>,
    headers: HeaderMap,
) -> Result<Json<GatewaySessionMessagePage<ui_models::SessionMessageRecord>>, ApiError> {
    let limit = query.limit.unwrap_or(DEFAULT_MESSAGE_PAGE_LIMIT);
    if limit == 0 || limit > MAX_MESSAGE_PAGE_LIMIT {
        return Err(ApiError::bad_request(format!(
            "message page limit must be between 1 and {MAX_MESSAGE_PAGE_LIMIT}"
        )));
    }
    let tenant = H::current_tenant_scope();
    let instance_query = InstanceQuery { directory: query.directory };
    let scope = H::resolve_session_scope_id_for_tenant(
        &tenant,
        Some(&H::resolve_directory(&instance_query, &headers)),
        None,
    )
    .ok_or_else(|| ApiError::bad_request("session project scope is required"))?;
    let before_seq_no = if let Some(raw) = query.cursor.as_deref() {
        let cursor = decode_cursor(raw)?;
        if cursor.session_id != session_id
            || cursor.scope != scope
            || cursor.platform_id != tenant.platform_id().as_ref()
            || cursor.company_id != tenant.company_id().as_ref()
            || &cursor.user_id != tenant.user_id()
        {
            return Err(ApiError::bad_request(
                "session message cursor does not match request scope",
            ));
        }
        Some(cursor.before_seq_no)
    } else {
        None
    };
    let load_tenant = tenant.clone();
    let load_scope = scope.clone();
    let load_id = session_id.clone();
    let (page, meta) = agent_database::run_isolated(move || {
        let page = H::load_session_message_page_scoped_for_tenant(
            &load_tenant,
            &load_id,
            Some(&load_scope),
            before_seq_no,
            limit,
        )?;
        let meta = H::load_session_ui_meta_scoped_for_tenant(&load_tenant, &load_id, &load_scope)?;
        Ok::<_, anyhow::Error>((page, meta))
    })
    .await
    .map_err(|error| ApiError::internal(error.to_string()))?
    .map_err(|error| ApiError::internal(error.to_string()))?;
    let total_count = meta
        .ok_or_else(|| ApiError::not_found(format!("session not found: {session_id}")))?
        .message_count;
    let next_cursor = if page.has_more {
        page.records
            .first()
            .map(|record| MessageCursor {
                session_id,
                platform_id: tenant.platform_id().as_ref().to_owned(),
                company_id: tenant.company_id().as_ref().to_owned(),
                user_id: tenant.user_id().clone(),
                scope,
                before_seq_no: record.seq_no,
            })
            .map(|cursor| encode_cursor(&cursor))
            .transpose()?
    } else {
        None
    };
    Ok(Json(GatewaySessionMessagePage {
        items: page.records,
        next_cursor,
        previous_cursor: None,
        total_count,
    }))
}

pub async fn session_ui_message_delta<H: UiHost>(
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(delta): Json<ui_models::SessionMessageDelta>,
) -> Result<Json<GatewaySessionMessageDeltaResponse>, ApiError> {
    if delta.session_id != session_id {
        return Err(ApiError::bad_request("delta session_id does not match path"));
    }
    let tenant = H::current_tenant_scope();
    let scope = H::resolve_session_scope_id_for_tenant(
        &tenant,
        Some(&H::resolve_directory(&query, &headers)),
        None,
    )
    .ok_or_else(|| ApiError::bad_request("session project scope is required"))?;
    let result = agent_database::run_isolated(move || {
        H::apply_session_message_delta_scoped_for_tenant(&tenant, &delta, Some(&scope))
    })
    .await
    .map_err(|error| ApiError::internal(error.to_string()))?;
    match result {
        Ok(result) => Ok(Json(GatewaySessionMessageDeltaResponse {
            upserted_rows: result.upserted_rows,
            truncated_rows: result.truncated_rows,
        })),
        Err(error) => Err(session_message_delta_api_error(error)),
    }
}

pub(super) fn session_message_delta_api_error(error: anyhow::Error) -> ApiError {
    use session_store::SessionMessageDeltaError;

    match error.downcast_ref::<SessionMessageDeltaError>() {
        Some(SessionMessageDeltaError::Invalid(_)) => ApiError::bad_request(error.to_string()),
        Some(SessionMessageDeltaError::Conflict(_)) => ApiError::conflict(error.to_string()),
        Some(SessionMessageDeltaError::NotFound) => ApiError::not_found(error.to_string()),
        None => ApiError::internal(error.to_string()),
    }
}

pub async fn session_ui_get<H: UiHost>(
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Option<SessionWithRaw>>, ApiError> {
    let tenant = H::current_tenant_scope();
    let scope = H::resolve_session_scope_id_for_tenant(
        &tenant,
        Some(&H::resolve_directory(&query, &headers)),
        None,
    );
    let id = session_id.clone();
    let session =
        agent_database::run_isolated(move || -> std::io::Result<Option<SessionWithRaw>> {
            let scope = scope.clone();
            let session = match H::load_session_scoped_for_tenant(&tenant, &id, scope.as_deref()) {
                Some(session) => session,
                None => return Ok(None),
            };
            let mut steps = Vec::with_capacity(session.steps.len());
            let session_id = session.id.clone();
            let llm_raw_step_indices = H::load_llm_raw_step_indices_scoped_for_tenant(
                &tenant,
                &session_id,
                scope.as_deref(),
            )?
            .into_iter()
            .collect();
            let mut batch_raw = if session.steps.is_empty() {
                None
            } else {
                H::load_llm_raw_all_turn_steps_scoped_for_tenant(
                    &tenant,
                    &session_id,
                    scope.as_deref(),
                )
                .transpose()?
            };
            for step in session.steps {
                let llm_raw = if let Some(ref mut raw_map) = batch_raw {
                    if let Some(turn_id) = step.turn_id.as_deref() {
                        raw_map.remove(&(turn_id.to_owned(), step.index))
                    } else {
                        let legacy_turn_id = format!("legacy-step-{}", step.index);
                        match raw_map.remove(&(legacy_turn_id, step.index)) {
                            Some(raw) => Some(raw),
                            None => H::load_llm_raw_step_scoped_for_tenant(
                                &tenant,
                                &session_id,
                                step.index,
                                scope.as_deref(),
                            )?,
                        }
                    }
                } else if let Some(turn_id) = step.turn_id.as_deref() {
                    H::load_llm_raw_turn_step_scoped_for_tenant(
                        &tenant,
                        &session_id,
                        turn_id,
                        step.index,
                        scope.as_deref(),
                    )?
                } else {
                    H::load_llm_raw_step_scoped_for_tenant(
                        &tenant,
                        &session_id,
                        step.index,
                        scope.as_deref(),
                    )?
                };
                steps.push(SessionStepWithRaw { step, llm_raw });
            }
            let agent_binding = H::load_session_agent_identity_scoped_for_tenant(
                &tenant,
                &session.id,
                scope.as_deref(),
            )?;
            Ok(Some(SessionWithRaw {
                agent_binding,
                id: session.id,
                title: session.title,
                messages: session.messages,
                message_ids: session.message_ids,
                calls: session.calls,
                steps,
                llm_raw_step_indices,
                created_ms: session.created_ms,
                updated_ms: session.updated_ms,
            }))
        })
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    let session = session.map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(session))
}

pub async fn session_ui_get_without_raw<H: UiHost>(
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Option<SessionWithRaw>>, ApiError> {
    let tenant = H::current_tenant_scope();
    let scope = H::resolve_session_scope_id_for_tenant(
        &tenant,
        Some(&H::resolve_directory(&query, &headers)),
        None,
    );
    let session = agent_database::run_isolated(move || {
        let session = H::load_session_scoped_for_tenant(&tenant, &session_id, scope.as_deref());
        let Some(session) = session else {
            return Ok(None);
        };
        let llm_raw_step_indices =
            H::load_llm_raw_step_indices_scoped_for_tenant(&tenant, &session.id, scope.as_deref())?
                .into_iter()
                .collect();
        let steps = session
            .steps
            .into_iter()
            .map(|step| SessionStepWithRaw { step, llm_raw: None })
            .collect();
        let agent_binding = H::load_session_agent_identity_scoped_for_tenant(
            &tenant,
            &session.id,
            scope.as_deref(),
        )?;
        Ok(Some(SessionWithRaw {
            agent_binding,
            id: session.id,
            title: session.title,
            messages: session.messages,
            message_ids: session.message_ids,
            calls: session.calls,
            steps,
            llm_raw_step_indices,
            created_ms: session.created_ms,
            updated_ms: session.updated_ms,
        }))
    })
    .await
    .map_err(|error| ApiError::internal(error.to_string()))?;
    let session = session.map_err(|error: std::io::Error| ApiError::internal(error.to_string()))?;
    Ok(Json(session))
}

pub async fn session_step_llm_raw_get<H: UiHost>(
    Path((session_id, turn_id, step_index)): Path<(String, String, u32)>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Option<Value>>, ApiError> {
    let tenant = H::current_tenant_scope();
    let scope = H::resolve_session_scope_id_for_tenant(
        &tenant,
        Some(&H::resolve_directory(&query, &headers)),
        None,
    );
    let raw = agent_database::run_isolated(move || {
        let legacy_step_turn_id = format!("legacy-step-{step_index}");
        if turn_id.trim().is_empty() || turn_id == "legacy" || turn_id == legacy_step_turn_id {
            return H::load_llm_raw_step_scoped_for_tenant(
                &tenant,
                &session_id,
                step_index,
                scope.as_deref(),
            );
        }
        let raw = H::load_llm_raw_turn_step_scoped_for_tenant(
            &tenant,
            &session_id,
            &turn_id,
            step_index,
            scope.as_deref(),
        )?;
        Ok(raw)
    })
    .await
    .map_err(|error| ApiError::internal(error.to_string()))?;
    let raw = raw.map_err(|error| ApiError::internal(error.to_string()))?;
    Ok(Json(raw))
}

pub async fn session_ui_save_request<H: UiHost>(
    path: Path<String>,
    query: Query<InstanceQuery>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<bool>, ApiError> {
    let body = session_port::ui_types::decode_ui_session(body)
        .map_err(|error| ApiError::bad_request(error.to_string()))?;
    session_ui_save::<H>(path, query, headers, Json(body)).await
}

pub async fn session_ui_save<H: UiHost>(
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(body): Json<ui_models::ChatSession>,
) -> Result<Json<bool>, ApiError> {
    let tenant = H::current_tenant_scope();
    if body.id != session_id {
        return Err(ApiError::bad_request("body.id does not match session_id"));
    }

    let directory = H::resolve_directory(&query, &headers);
    let validated =
        session_port::SessionScope::new(tenant.clone(), &directory).map_err(lifecycle_api_error)?;
    let directory = validated.directory().to_string_lossy().into_owned();
    let scope = H::resolve_session_scope_id_for_tenant(&tenant, Some(&directory), None)
        .ok_or_else(|| ApiError::bad_request("session project scope is required"))?;
    tracing::debug!(
        target: "vw_agent",
        session_id = %body.id,
        directory = %directory,
        scope = ?scope,
        message_count = body.messages.len(),
        omitted_step_count = body.steps.len(),
        omitted_call_count = body.calls.len(),
        "gateway saving session ui content"
    );
    let path = agent_database::run_isolated(move || {
        if H::load_session_meta_scoped_for_tenant(&tenant, &body.id, Some(&scope))?.is_none() {
            H::reserve(&tenant, &scope, &body.id, &directory, body.created_ms)?;
        }
        H::save_session_ui_content_scoped_for_tenant(&tenant, &body, Some(&scope))
    })
    .await
    .map_err(|e| ApiError::internal(e.to_string()))?;
    let _path = path.map_err(|error| {
        if error.to_string().contains("stale session UI content")
            || error.to_string().contains("session history conflict")
        {
            ApiError::conflict(error.to_string())
        } else {
            ApiError::internal(error.to_string())
        }
    })?;
    Ok(Json(true))
}

pub async fn session_ui_previews<H: UiHost>(
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<ui_models::ChatSessionMeta>>, ApiError> {
    let tenant = H::current_tenant_scope();
    let scope = H::resolve_session_scope_id_for_tenant(
        &tenant,
        Some(&H::resolve_directory(&query, &headers)),
        None,
    );
    let previews = agent_database::run_isolated(move || {
        H::load_sessions_scoped_for_tenant(&tenant, scope.as_deref())
    })
    .await
    .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(previews))
}

pub async fn session_ui_preview_meta<H: UiHost>(
    Path(session_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Option<ui_models::ChatSessionMeta>>, ApiError> {
    let tenant = H::current_tenant_scope();
    let scope = if has_explicit_directory(&query, &headers) {
        Some(
            H::resolve_session_scope_id_for_tenant(
                &tenant,
                Some(&H::resolve_directory(&query, &headers)),
                None,
            )
            .ok_or_else(|| ApiError::bad_request("session project scope is required"))?,
        )
    } else {
        None
    };
    let meta = agent_database::run_isolated(move || match scope {
        Some(scope) => H::load_session_meta_scoped_for_tenant(&tenant, &session_id, Some(&scope)),
        None => Ok(H::session_preview_meta_for_tenant(&tenant, &session_id)),
    })
    .await
    .map_err(|e| ApiError::internal(e.to_string()))?
    .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(meta))
}

pub async fn session_archived_get<H: UiHost>(
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<String>>, ApiError> {
    let tenant = H::current_tenant_scope();
    let scope = H::resolve_session_scope_id_for_tenant(
        &tenant,
        Some(&H::resolve_directory(&query, &headers)),
        None,
    );
    let ids = agent_database::run_isolated(move || {
        H::load_archived_session_ids_scoped_for_tenant(&tenant, scope.as_deref())
            .into_iter()
            .collect::<Vec<String>>()
    })
    .await
    .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(ids))
}

pub async fn session_archived_put<H: UiHost>(
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(body): Json<Vec<String>>,
) -> Result<Json<bool>, ApiError> {
    let tenant = H::current_tenant_scope();
    let scope = H::resolve_session_scope_id_for_tenant(
        &tenant,
        Some(&H::resolve_directory(&query, &headers)),
        None,
    );
    agent_database::run_isolated(move || {
        let set: std::collections::HashSet<String> = body.into_iter().collect();
        H::save_archived_session_ids_scoped_for_tenant(&tenant, &set, scope.as_deref());
    })
    .await
    .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(true))
}

pub async fn session_path_get<H: UiHost>(
    Path(session_id): Path<String>,
) -> Result<Json<Option<String>>, ApiError> {
    let id = session_id.clone();
    let path = agent_database::run_isolated(move || {
        H::session_file_path(&id).map(|p| p.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(path))
}

pub async fn session_scope_get<H: UiHost>() -> Result<Json<Option<String>>, ApiError> {
    let tenant = H::current_tenant_scope();
    let scope = agent_database::run_isolated(move || {
        session_store::ui_store::with_tenant_scope_sync(tenant, H::current_session_scope)
    })
    .await
    .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(scope))
}

pub async fn session_scope_put<H: UiHost>(
    Json(body): Json<GatewaySessionScopeBody>,
) -> Result<Json<bool>, ApiError> {
    let tenant = H::current_tenant_scope();
    agent_database::run_isolated(move || {
        session_store::ui_store::with_tenant_scope_sync(tenant, || {
            H::set_session_scope(body.scope.as_deref())
        })
    })
    .await
    .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(true))
}

pub async fn session_ui_get_any<H: UiHost>(
    Path(session_id): Path<String>,
) -> Result<Json<Option<ui_models::ChatSession>>, ApiError> {
    let tenant = H::current_tenant_scope();
    let id = session_id.clone();
    let session =
        agent_database::run_isolated(move || H::load_session_any_for_tenant(&tenant, &id))
            .await
            .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(session))
}

#[cfg(test)]
#[path = "ui_ops_tests.rs"]
mod tests;
