use super::*;
use vw_api_acp_model::native_options::{
    AcpNativeError, AcpNativeResponse, AcpNativeSelection, AcpNativeSessionUpdate,
};

pub(super) fn routes<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route(&format!("{SESSIONS}/{{session}}/acp-native-options"), get(read).put(update))
}

async fn read(
    Extension(tenant): Extension<TenantScope>,
    Path((project, id)): Path<(String, String)>,
    authority: terminal::Authority,
) -> Result<Json<AcpNativeResponse>, WorkbenchError> {
    access(project_scope(tenant, project)?, id, authority, None).await
}

async fn update(
    Extension(tenant): Extension<TenantScope>,
    Path((project, id)): Path<(String, String)>,
    authority: terminal::Authority,
    Json(update): Json<AcpNativeSessionUpdate>,
) -> Result<Json<AcpNativeResponse>, WorkbenchError> {
    access(project_scope(tenant, project)?, id, authority, Some(update)).await
}

// Reserve the same logical tab that send_message admits, including the interval
// before the runtime obtains its lifecycle lock. Cancellation releases the tab.
struct Reservation(String);

impl Drop for Reservation {
    fn drop(&mut self) {
        WORKBENCH.lock().native_edits.remove(&self.0);
    }
}

pub(super) async fn access(
    scope: ProjectScope,
    id: String,
    authority: terminal::Authority,
    update: Option<AcpNativeSessionUpdate>,
) -> Result<Json<AcpNativeResponse>, WorkbenchError> {
    let (directory, agent) = {
        let mut workbench = WORKBENCH.lock();
        let session = workbench.session_mut(&scope, &id)?;
        let CliWorkbenchTarget::Acp { agent } = &session.info.target else {
            return Err(not_found());
        };
        let acp = session.acp.as_ref().ok_or_else(not_found)?;
        if acp.employee_scope.is_some() || acp.options.model_source != AcpModelSource::CliLocal {
            return Err(not_found());
        }
        if session.turn.is_some() || session.info.state != ProcessState::Ready {
            return Ok(Json(AcpNativeResponse::Failed(AcpNativeError::Busy)));
        }
        let target = (session.info.directory.clone(), agent.clone());
        #[cfg(target_os = "macos")]
        if workbench.acp_recovery.contains_key(&id) {
            authority.require()?;
        }
        #[cfg(not(target_os = "macos"))]
        let _ = authority;
        if !workbench.native_edits.insert(id.clone()) {
            return Ok(Json(AcpNativeResponse::Failed(AcpNativeError::Busy)));
        }
        target
    };
    let _reservation = Reservation(id.clone());
    let patch = update.as_ref().map(|update| match update {
        AcpNativeSessionUpdate::Clear => None,
        AcpNativeSessionUpdate::Set { acp_native_selection } => Some(acp_native_selection.clone()),
    });
    let session_id = id.clone();
    let project = scope.project_id().as_ref().to_owned();
    let result =
        Host::with_tenant_instance(scope.tenant_scope().clone(), directory.clone(), move || {
            Box::pin(async move {
                if agent_project::instance::project().is_none_or(|p| p.id != project)
                    || !tokio::fs::canonicalize(&directory)
                        .await
                        .is_ok_and(|p| p == FsPath::new(&directory))
                {
                    return Ok(Err(AcpNativeError::MissingDirectory));
                }
                let Some(profile) = Host::agent(&agent).await else {
                    return Ok(Err(AcpNativeError::SourceMismatch));
                };
                let config_agent_profile::AgentRuntime::Acp { backend } = profile.runtime else {
                    return Ok(Err(AcpNativeError::SourceMismatch));
                };
                if profile.force_model_selection
                    || backend == acp_agent_registry::EMPLOYEE_ACP_BACKEND
                {
                    return Ok(Err(AcpNativeError::SourceMismatch));
                }
                let host = crate::session::llm::workbench_controls_host();
                let result = llm_runtime::acp::controls::bound_native_session(
                    &host,
                    &session_id,
                    &directory,
                    Some(&backend),
                    update,
                )
                .await;
                Ok(result)
            })
        })
        .await
        .map_err(|_| unavailable())?;
    let catalog = match result {
        Ok(catalog) => catalog,
        Err(error) => return Ok(Json(AcpNativeResponse::Failed(error))),
    };
    if let Some(selection) = patch {
        confirm(&mut WORKBENCH.lock(), &scope, &id, selection)?;
    }
    Ok(Json(if catalog.options.is_empty() {
        AcpNativeResponse::NoCapability
    } else {
        AcpNativeResponse::Catalog(catalog)
    }))
}

fn confirm(
    workbench: &mut Workbench,
    scope: &ProjectScope,
    id: &str,
    selection: Option<AcpNativeSelection>,
) -> Result<(), WorkbenchError> {
    let session = workbench.session_mut(scope, id)?;
    let acp = session.acp.as_mut().ok_or_else(not_found)?;
    // The runtime has committed already. Never send the old value again, even
    // if the secondary recovery snapshot cannot be written.
    acp.options.acp_native_selection = selection.clone();
    session.info.acp_native_selection = selection;
    #[cfg(target_os = "macos")]
    if let Some(tracked) = workbench.acp_recovery.get(id) {
        tracked.confirm_native(
            scope,
            id,
            workbench.sessions[id].info.acp_native_selection.clone(),
        )?;
    }
    Ok(())
}
