use super::message_ops::Host;
use crate::gateway::{ApiError, instance::InstanceQuery};
use axum::response::{IntoResponse, Response};
use axum::{
    Json,
    extract::{Path, Query},
    http::HeaderMap,
};
use session_engine::agent_binding::AgentBinding;
use vw_api_acp_model::native_options::{
    AcpNativeDraft, AcpNativeDraftRequest, AcpNativeError, AcpNativeResponse, AcpNativeSelection,
    AcpNativeSessionUpdate,
};
use vw_api_acp_model::{
    acp_model_source::{AcpModelSourceUpdate, AcpSessionModelSelection},
    acp_session::{AcpSessionOptions, AcpSessionSelection},
};
impl gateway_session::acp_host::AcpHost for Host {
    async fn native_draft(
        draft: AcpNativeDraft,
        backend: String,
        directory: String,
        form: String,
        intent: Option<AcpNativeSelection>,
    ) -> AcpNativeResponse {
        use llm_runtime::acp::host::{DraftAccess, DraftScope};
        let scope = DraftScope {
            gateway: "session",
            identity: &draft.agent,
            form: &form,
            project: &draft.project_id,
            directory: std::path::Path::new(&directory),
            backend: &backend,
        };
        llm_runtime::acp::source_selection::discovery::discover::<
            crate::session::llm::NativeOptionsHost,
        >(scope, intent, |cfg| {
            // Only the reviewed executable with its exact arguments can use the
            // read-only, offline draft sandbox. Project overrides stay stateless.
            // The reviewed Codex bridge spawns an app-server, which the draft
            // sandbox forbids. Keep stateless discovery and defer to the live session.
            if cfg!(target_os = "macos")
                && backend != "codex"
                && cfg.env.is_empty()
                && acp_agent_registry::agent_registry::built_in_agent_key(&backend)
                    == Some(backend.as_str())
                && acp_agent_registry::reviewed_agent_command(&backend)
                    .ok()
                    .flatten()
                    .is_some_and(|(command, args)| command == cfg.command && args == cfg.args)
                && acp_agent_registry::verify_reviewed_agent_executable(&backend, &cfg.command)
                    .is_ok()
            {
                Ok(DraftAccess::Preview)
            } else {
                Ok(DraftAccess::StatelessOnly)
            }
        })
        .await
    }
    async fn native_session(
        session: &str,
        directory: &str,
        backend: &str,
        update: Option<AcpNativeSessionUpdate>,
    ) -> AcpNativeResponse {
        let host = crate::session::llm::workbench_controls_host();
        match llm_runtime::acp::controls::bound_native_session(
            &host,
            session,
            directory,
            Some(backend),
            update,
        )
        .await
        {
            Ok(catalog) if catalog.options.is_empty() => AcpNativeResponse::NoCapability,
            Ok(catalog) => AcpNativeResponse::Catalog(catalog),
            Err(error) => AcpNativeResponse::Failed(error),
        }
    }
    fn annotate_model_source(options: &mut AcpSessionOptions, agent: &str) {
        crate::session::llm::annotate_acp_model_source(options, agent);
    }
    async fn read_options(session: &str, directory: &str) -> Result<AcpSessionOptions, String> {
        crate::session::llm::read_acp_session_options(session, directory).await
    }
    async fn select_option(
        session: &str,
        directory: &str,
        selection: AcpSessionSelection,
    ) -> Result<AcpSessionOptions, String> {
        crate::session::llm::select_acp_session_option(session, directory, selection).await
    }
    async fn select_model_source(
        session: &str,
        directory: &str,
        update: AcpModelSourceUpdate,
    ) -> Result<AcpSessionOptions, String> {
        crate::session::llm::select_acp_model_source(session, directory, update).await
    }
    async fn validate_model_source(
        session: &str,
        update: &AcpModelSourceUpdate,
    ) -> Result<AcpSessionOptions, String> {
        crate::session::llm::validate_acp_model_source(session, update).await
    }
    async fn load_binding(project: &str, session: &str) -> anyhow::Result<Option<AgentBinding>> {
        crate::session::agent_binding::load_scoped(project, session).await
    }
    async fn save_binding(
        project: &str,
        session: &str,
        binding: &AgentBinding,
    ) -> anyhow::Result<()> {
        crate::session::agent_binding::save_scoped(project, session, binding).await
    }
    async fn fork_started(project: &str, session: &str) -> anyhow::Result<Option<bool>> {
        crate::session::fork_execution::load_scoped(project, session)
            .await
            .map(|state| state.map(|state| state.started))
    }
    async fn agent(name: &str) -> Option<config_agent::DelegateAgentConfig> {
        crate::agent::get(name).await
    }
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DraftQuery {
    form: String,
}

pub(super) async fn draft(
    query: Result<Query<DraftQuery>, axum::extract::rejection::QueryRejection>,
    headers: HeaderMap,
    body: Result<Json<AcpNativeDraftRequest>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<AcpNativeResponse>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::bad_request("Invalid ACP draft scope"))?;
    if headers.contains_key("x-directory")
        || query.form.trim().is_empty()
        || query.form.len() > 128
        || query.form.chars().any(char::is_control)
    {
        return Err(ApiError::bad_request("Invalid ACP draft scope"));
    }
    let Json(request) = body.map_err(|_| ApiError::bad_request("Invalid ACP draft"))?;
    Ok(Json(gateway_session::acp_options::draft::<Host>(query.form, request).await))
}

#[derive(serde::Deserialize)]
pub(super) struct OptionsQuery {
    directory: Option<String>,
    #[serde(default)]
    native: bool,
}

pub(super) async fn get(
    path: Path<String>,
    Query(query): Query<OptionsQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let instance = Query(gateway_instance::host::InstanceQuery { directory: query.directory });
    if query.native {
        return Ok(Json(
            gateway_session::acp_options::native::<Host>(path, instance, headers, None).await,
        )
        .into_response());
    }
    gateway_session::acp_options::get::<Host>(path, instance, headers)
        .await
        .map(IntoResponse::into_response)
}

pub(super) async fn set(
    path: Path<String>,
    Query(query): Query<OptionsQuery>,
    headers: HeaderMap,
    body: Result<Json<serde_json::Value>, axum::extract::rejection::JsonRejection>,
) -> Result<Response, ApiError> {
    let instance = Query(gateway_instance::host::InstanceQuery { directory: query.directory });
    let Json(body) = body.map_err(|_| ApiError::bad_request("Invalid ACP update"))?;
    if query.native {
        let Ok(update) = serde_json::from_value(body) else {
            return Ok(Json(AcpNativeResponse::Failed(AcpNativeError::Rejected)).into_response());
        };
        return Ok(Json(
            gateway_session::acp_options::native::<Host>(path, instance, headers, Some(update))
                .await,
        )
        .into_response());
    }
    let selection =
        serde_json::from_value(body).map_err(|_| ApiError::bad_request("Invalid ACP selection"))?;
    gateway_session::acp_options::set::<Host>(path, instance, headers, Json(selection))
        .await
        .map(IntoResponse::into_response)
}
pub(super) async fn set_source(
    path: Path<String>,
    query: Query<InstanceQuery>,
    headers: HeaderMap,
    body: Json<AcpModelSourceUpdate>,
) -> Result<Json<AcpSessionOptions>, ApiError> {
    gateway_session::acp_options::set_source::<Host>(
        path,
        Query(gateway_instance::host::InstanceQuery { directory: query.0.directory }),
        headers,
        body,
    )
    .await
}
pub(super) async fn source_capabilities(path: Path<String>) -> Json<AcpSessionOptions> {
    gateway_session::acp_options::source_capabilities::<Host>(path).await
}

pub(super) async fn validate_source(
    path: Path<String>,
    query: Query<InstanceQuery>,
    headers: HeaderMap,
    body: Json<AcpSessionModelSelection>,
) -> Result<Json<AcpSessionOptions>, ApiError> {
    gateway_session::acp_options::validate_source::<Host>(
        path,
        Query(gateway_instance::host::InstanceQuery { directory: query.0.directory }),
        headers,
        body,
    )
    .await
}
