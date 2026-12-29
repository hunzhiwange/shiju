use vw_api_acp_model::native_options::{
    AcpNativeDraftRequest, AcpNativeError as Failure, AcpNativeResponse as Response,
    AcpNativeSessionUpdate,
};
use vw_api_transport::id::{ProjectId, ProjectScope};

use crate::acp_host::AcpHost;
use crate::session_host::SessionHost;
use axum::{Json, extract::Path};
use axum::{extract::Query, http::HeaderMap};
use gateway_instance::host::InstanceQuery;
use gateway_types::ApiError;
use ordered_id as id;
use session_engine::agent_binding::AgentBinding;
use vw_api_acp_model::acp_model_source::{AcpModelSourceUpdate, AcpSessionModelSelection};
use vw_api_acp_model::acp_session::{AcpSessionOptions, AcpSessionSelection};
pub async fn get<H: AcpHost + SessionHost>(
    path: Path<String>,
    query: Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<AcpSessionOptions>, ApiError> {
    let session = crate::session_ops::ui_session_get::<H>(path, query, headers).await?.0;
    let mut options = H::read_options(&session.id, &session.directory)
        .await
        .map_err(|_| ApiError::bad_request("ACP options unavailable"))?;
    if options.model_source_capabilities.is_empty()
        && let Some(binding) = H::load_binding(&session.project_id, &session.id)
            .await
            .map_err(|_| ApiError::bad_request("ACP binding unavailable"))?
        && let Some(agent) = binding.identity().acp_agent
    {
        H::annotate_model_source(&mut options, &agent);
    }
    Ok(Json(options))
}

pub async fn set<H: AcpHost + SessionHost>(
    path: Path<String>,
    query: Query<InstanceQuery>,
    headers: HeaderMap,
    Json(selection): Json<AcpSessionSelection>,
) -> Result<Json<AcpSessionOptions>, ApiError> {
    let session = crate::session_ops::ui_session_get::<H>(path, query, headers).await?.0;
    let Some(_guard) = session_engine::message::try_lock_stream_prompt(
        &H::current_tenant_scope(),
        &session.project_id,
        &session.id,
    ) else {
        return Err(ApiError::bad_request("ACP session is busy"));
    };
    if let Some(binding) = H::load_binding(&session.project_id, &session.id)
        .await
        .map_err(|_| ApiError::bad_request("ACP binding unavailable"))?
        && (binding.is_employee() || binding.force_model_selection)
        && H::read_options(&session.id, &session.directory)
            .await
            .map_err(|_| ApiError::bad_request("ACP options unavailable"))?
            .acp_model_source
            == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal
    {
        return Err(ApiError::bad_request("ACP native options are locked"));
    }
    H::select_option(&session.id, &session.directory, selection)
        .await
        .map(Json)
        .map_err(ApiError::bad_request)
}

pub async fn set_source<H: AcpHost + SessionHost>(
    path: Path<String>,
    query: Query<InstanceQuery>,
    headers: HeaderMap,
    Json(update): Json<AcpModelSourceUpdate>,
) -> Result<Json<AcpSessionOptions>, ApiError> {
    let session = crate::session_ops::ui_session_get::<H>(path, query, headers).await?.0;
    let _guard = session_engine::message::lock_stream_prompt(
        &H::current_tenant_scope(),
        &session.project_id,
        &session.id,
    )
    .await;
    let fork_state = H::fork_started(&session.project_id, &session.id)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    let fork_selectable = fork_state.as_ref().is_some_and(|state| !*state);
    if fork_state.is_some_and(|state| state)
        || (!fork_selectable && !session.is_first_response_pending())
    {
        return Err(ApiError::bad_request("changing a session model requires a new session"));
    }
    let previous_binding = H::load_binding(&session.project_id, &session.id)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    if !fork_selectable
        && let Some(binding) = previous_binding.as_ref()
        && binding.identity().acp_agent.as_deref() != Some(update.agent.as_str())
    {
        return Err(ApiError::bad_request("ACP agent does not match the session binding"));
    }
    H::with_tenant_instance(H::current_tenant_scope(), session.directory.clone(), move || {
        Box::pin(async move {
            let preference = if fork_selectable {
                let inherited = previous_binding.as_ref().filter(|binding| {
                    binding.identity().acp_agent.as_deref() == Some(update.agent.as_str())
                });
                let agent = inherited
                    .as_ref()
                    .map(|binding| binding.agent.clone())
                    .unwrap_or_else(|| format!("acp-{}", update.agent));
                let definition = H::agent(&agent).await.ok_or_else(|| {
                    ApiError::bad_request(format!("unknown or disabled agent: {agent}"))
                })?;
                Some(
                    inherited
                        .cloned()
                        .unwrap_or_else(|| AgentBinding::from_definition(agent, &definition)),
                )
            } else {
                None
            };
            if preference.as_ref().or(previous_binding.as_ref()).is_some_and(|binding| {
                (binding.force_model_selection || binding.is_employee())
                    && update.selection.source
                        == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal
            }) {
                return Err(ApiError::bad_request("ACP model source is locked"));
            }
            let options = H::select_model_source(&session.id, &session.directory, update)
                .await
                .map_err(ApiError::bad_request)?;
            if let Some(preference) = preference {
                H::save_binding(&session.project_id, &session.id, &preference)
                    .await
                    .map_err(|e| ApiError::bad_request(e.to_string()))?;
            }
            Ok(Json(options))
        })
    })
    .await
}

pub async fn source_capabilities<H: AcpHost + SessionHost>(
    Path(agent): Path<String>,
) -> Json<AcpSessionOptions> {
    let mut options = AcpSessionOptions::default();
    H::annotate_model_source(&mut options, &agent);
    Json(options)
}

pub async fn validate_source<H: AcpHost>(
    Path(agent): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(selection): Json<AcpSessionModelSelection>,
) -> Result<Json<AcpSessionOptions>, ApiError> {
    if !crate::shared::has_explicit_directory(&query, &headers) {
        return Err(ApiError::bad_request("请先选择项目目录"));
    }
    let directory = H::resolve_directory(&query, &headers);
    H::with_tenant_instance(H::current_tenant_scope(), directory, move || {
        Box::pin(async move {
            let probe = id::ascending(id::Prefix::Session, None)
                .map_err(|error| ApiError::internal(error.to_string()))?;
            H::validate_model_source(&probe, &AcpModelSourceUpdate { agent, selection })
                .await
                .map(Json)
                .map_err(ApiError::bad_request)
        })
    })
    .await
}

async fn visible_project<H: AcpHost>(project: &str) -> Option<agent_project::Info> {
    let scope =
        ProjectScope::new(H::current_tenant_scope(), ProjectId::from(project.to_owned())).ok()?;
    let info = agent_project::visible_project(&scope).await.ok()??;
    (info.id == project).then_some(info)
}

fn backend(binding: &AgentBinding) -> Result<String, Failure> {
    if binding.force_model_selection || binding.is_employee() {
        return Err(Failure::SourceMismatch);
    }
    binding.identity().acp_agent.ok_or(Failure::BackendMismatch)
}

pub async fn draft<H: AcpHost + SessionHost>(
    form: String,
    request: AcpNativeDraftRequest,
) -> Response {
    let (draft, intent) = match request {
        AcpNativeDraftRequest::Query(draft) => (draft, None),
        AcpNativeDraftRequest::Preview { draft, acp_native_selection } => {
            (draft, Some(acp_native_selection))
        }
    };
    let tenant = H::current_tenant_scope();
    if let Some(selection) = &intent
        && let Err(error) = selection.validate()
    {
        return Response::Failed(error);
    }
    let Some(project) = visible_project::<H>(&draft.project_id).await else {
        return Response::Failed(Failure::MissingDirectory);
    };
    let directory = project.worktree.clone();
    if !std::path::Path::new(&directory).is_absolute()
        || !tokio::fs::metadata(&directory).await.is_ok_and(|m| m.is_dir())
        || H::ensure_ready(&directory).is_err()
    {
        return Response::Failed(Failure::MissingDirectory);
    }
    // Use the authorized project directly. Normal instance bootstrap can register
    // directories and caches contexts by path across tenants.
    let context = agent_project::instance::Context {
        directory: directory.clone(),
        worktree: directory.clone(),
        project,
    };
    H::with_tenant_scope(
        tenant,
        agent_project::instance::provide_context(context, async move {
            let Some(profile) = H::agent(&draft.agent).await else {
                return Response::Failed(Failure::BackendMismatch);
            };
            let binding = AgentBinding::from_definition(draft.agent.clone(), &profile);
            let backend = match backend(&binding) {
                Ok(value) => value,
                Err(error) => return Response::Failed(error),
            };
            if intent.as_ref().is_some_and(|s| s.backend != backend) {
                return Response::Failed(Failure::BackendMismatch);
            }
            H::native_draft(draft, backend, directory, form, intent).await
        }),
    )
    .await
}

pub async fn native<H: AcpHost + SessionHost>(
    Path(id): Path<String>,
    query: Query<InstanceQuery>,
    headers: HeaderMap,
    update: Option<AcpNativeSessionUpdate>,
) -> Response {
    let tenant = H::current_tenant_scope();
    // Authorize by stored identity before considering any caller directory.
    let Ok(session) = H::with_tenant_scope(tenant.clone(), H::get_any(&id)).await else {
        return Response::Failed(Failure::MissingDirectory);
    };
    let directory = if crate::shared::has_explicit_directory(&query, &headers) {
        H::resolve_directory(&query, &headers)
    } else {
        session.directory.clone()
    };
    if crate::stream::acp_history::validate_scope(&session, &id, &session.project_id, &directory)
        .is_err()
        || visible_project::<H>(&session.project_id).await.is_none()
    {
        return Response::Failed(Failure::MissingDirectory);
    }
    let Some(_guard) =
        session_engine::message::try_lock_stream_prompt(&tenant, &session.project_id, &id)
    else {
        return Response::Failed(Failure::Busy);
    };
    let binding = match H::load_binding(&session.project_id, &id).await {
        Ok(Some(binding)) => binding,
        Ok(None) => return Response::Failed(Failure::ConnectionRequired),
        Err(_) => return Response::Failed(Failure::Rejected),
    };
    let backend = match backend(&binding) {
        Ok(value) => value,
        Err(error) => return Response::Failed(error),
    };
    H::native_session(&id, &session.directory, &backend, update).await
}

/// A delegated child has an explicit provider/model and no CLI-local selection.
/// Nova requires owner approval at both initialize and session/new.
pub fn controlled_backend(
    backend: &str,
    source: vw_api_acp_model::acp_model_source::AcpModelSource,
) -> Result<(), vw_api_session::CollaborationError> {
    if backend == "nova" && source == vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel {
        Ok(())
    } else {
        Err(vw_api_session::CollaborationError::InsufficientCapability)
    }
}
