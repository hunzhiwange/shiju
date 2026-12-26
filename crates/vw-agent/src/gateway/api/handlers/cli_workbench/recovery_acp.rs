use std::sync::Arc;
use vw_api_acp_model::native_options::AcpNativeSelection;

use llm_runtime::acp::recovery::{WorkbenchAnchor, WorkbenchReopenError};
use vw_api_types::cli_workbench::{
    CliWorkbenchAgentActivity as Activity, CliWorkbenchRecoveryReason as Reason,
};

use super::{
    recovery::{blocking, store_error},
    recovery_store::{
        AttemptOwner, NativeSessionRef, RecoveryLaunch, RecoveryRecord, RecoveryStore,
        RecoveryTarget,
    },
    terminal::{Authority, process_identity},
    *,
};

pub(super) struct Tracked {
    store: Arc<RecoveryStore>,
    owner: AttemptOwner,
    generation: i64,
    anchor: Option<WorkbenchAnchor>,
}

impl Tracked {
    pub(super) fn begin_turn(
        &mut self,
        scope: &ProjectScope,
        session: &str,
        request: &str,
    ) -> Result<(), WorkbenchError> {
        let record =
            self.store.begin_acp_turn(scope, session, self.owner, request).map_err(store_error)?;
        self.generation = record.attempt.expect("an accepted turn owns an attempt").generation;
        Ok(())
    }

    pub(super) fn confirm_native(
        &self,
        scope: &ProjectScope,
        session: &str,
        selection: Option<AcpNativeSelection>,
    ) -> Result<(), WorkbenchError> {
        self.store
            .update_acp_native(scope, session, self.generation, self.owner, selection)
            .map_err(store_error)
    }

    pub(super) fn release_stopped(&self, scope: &ProjectScope, session: &str) {
        let _ = self.store.release_stopped_acp(scope, session, self.owner);
    }

    pub(super) fn settle(&self, scope: &ProjectScope, session: &str, disconnected: bool) {
        if !disconnected {
            let _ = self.store.observe_activity(scope, session, self.generation, Activity::Idle);
        }
    }
}

pub(super) async fn supported_targets(
    scope: &ProjectScope,
    directories: &std::collections::HashSet<String>,
) -> Vec<CliWorkbenchTarget> {
    let mut profiles = std::collections::BTreeSet::new();
    for directory in directories {
        let Ok(config) =
            crate::config::get_project_for_tenant(scope.tenant_scope(), FsPath::new(directory))
                .await
        else {
            continue;
        };
        for (agent, definition) in agent_config::catalog::merged_agent_catalog(&config.agents) {
            if definition.enabled
                && let config_agent_profile::AgentRuntime::Acp { backend } = definition.runtime
                && backend != acp_agent_registry::EMPLOYEE_ACP_BACKEND
                && acp_client::AcpClient::ensure_desktop_native_access(&backend, false).is_ok()
                && llm_runtime::acp::model_source::drivers::capabilities(&backend).iter().any(
                    |capability| matches!(capability, AcpModelSourceCapability::Supported { .. }),
                )
            {
                profiles.insert(agent);
            }
        }
    }
    profiles.into_iter().map(|agent| CliWorkbenchTarget::Acp { agent }).collect()
}

pub(super) fn attached(scope: &ProjectScope, record: &RecoveryRecord) -> bool {
    let mut workbench = WORKBENCH.lock();
    workbench.session_mut(scope, &record.session_id).is_ok_and(|session| {
        session.refresh_process_state();
        session.turn.is_some()
            || matches!(session.info.state, ProcessState::Ready | ProcessState::Stopping)
    })
}

fn authenticated_turn<'a>(
    workbench: &'a Workbench,
    tenant: &TenantScope,
    session: &str,
    assistant: Option<&str>,
) -> anyhow::Result<&'a Session> {
    workbench
        .sessions
        .get(session)
        .filter(|entry| {
            entry.scope.tenant_scope() == tenant
                && assistant.is_some()
                && entry.info.state != ProcessState::Stopping
                && entry.turn.as_ref().and_then(|turn| turn.assistant_message_id.as_deref())
                    == assistant
        })
        .ok_or_else(|| anyhow::anyhow!("ACP workbench turn is inactive"))
}

pub(crate) fn anchor(
    tenant: &TenantScope,
    session: &str,
    cwd: &FsPath,
    assistant: Option<&str>,
) -> anyhow::Result<Option<Option<WorkbenchAnchor>>> {
    let workbench = WORKBENCH.lock();
    let Some(tracked) = workbench.acp_recovery.get(session) else { return Ok(None) };
    let entry = authenticated_turn(&workbench, tenant, session, assistant)?;
    anyhow::ensure!(FsPath::new(&entry.info.directory) == cwd, "ACP workbench directory changed");
    Ok(Some(tracked.anchor.clone()))
}

pub(crate) fn record_peer(
    tenant: &TenantScope,
    session: &str,
    assistant: Option<&str>,
    anchor: WorkbenchAnchor,
    pid: u32,
) -> anyhow::Result<()> {
    let child =
        process_identity(pid).ok_or_else(|| anyhow::anyhow!("ACP workbench process exited"))?;
    let mut workbench = WORKBENCH.lock();
    let scope = authenticated_turn(&workbench, tenant, session, assistant)?.scope.clone();
    let tracked = workbench
        .acp_recovery
        .get_mut(session)
        .ok_or_else(|| anyhow::anyhow!("ACP workbench turn is inactive"))?;
    tracked
        .store
        .record_acp_peer(
            &scope,
            session,
            tracked.generation,
            child,
            NativeSessionRef::Acp {
                id: anchor.id.clone(),
                backend: anchor.backend.clone(),
                installation_id: anchor.installation_id.clone(),
            },
        )
        .map_err(|_| anyhow::anyhow!("Could not reserve the original ACP workbench session"))?;
    tracked.anchor = Some(anchor);
    Ok(())
}

pub(super) async fn start(
    session: Session,
    authority: Authority,
) -> Result<(StatusCode, Json<CliWorkbenchSession>), WorkbenchError> {
    let supervisor = authority.recovery().ok_or_else(unavailable)?;
    let _gate = supervisor.gate.lock().await;
    authority.require()?;
    let state = supervisor.identity()?;
    let store = supervisor.journal().await?;
    let CliWorkbenchTarget::Acp { agent } = &session.info.target else { return Err(unavailable()) };
    let launch = RecoveryLaunch {
        host_id: state.host.clone(),
        directory: session.info.directory.clone(),
        target: RecoveryTarget::Acp {
            agent: agent.clone(),
            options: session.acp.as_ref().ok_or_else(unavailable)?.options.clone(),
        },
    };
    let (scope, id, owner, journal) =
        (session.scope.clone(), session.info.id.clone(), state.owner, store.clone());
    let record =
        blocking(move || journal.create(&scope, &id, launch, true, owner).map_err(store_error))
            .await?;
    publish(session, store, state.owner, record.attempt.unwrap().generation, None)
}

pub(super) async fn reopen(
    scope: ProjectScope,
    store: Arc<RecoveryStore>,
    record: RecoveryRecord,
    authority: Authority,
) -> Result<(), WorkbenchError> {
    authority.require()?;
    let RecoveryTarget::Acp { agent, mut options } = record.launch.target else {
        return Err(unavailable());
    };
    let Some(NativeSessionRef::Acp { id, backend, installation_id }) = record.reference else {
        return Err(not_found());
    };
    let anchor = WorkbenchAnchor { id, backend, installation_id };
    let attempt = record.attempt.ok_or_else(unavailable)?;
    let directory = record.launch.directory;
    let session_id = record.session_id;
    let child_access =
        child_access::ChildAccess::start(&scope, &session_id).await.map_err(|_| unavailable())?;
    let result = load_original(
        scope.clone(),
        session_id.clone(),
        directory.clone(),
        agent.clone(),
        options.clone(),
        anchor.clone(),
    )
    .await;
    options.acp_native_selection = result.map_err(reopen_error)?;
    let confirmed = options.acp_native_selection.clone();
    authority.require()?;
    let (journal, journal_scope, journal_id) = (store.clone(), scope.clone(), session_id.clone());
    blocking(move || {
        journal
            .confirm_acp_reopen(&journal_scope, &journal_id, attempt.generation, confirmed)
            .map_err(store_error)
    })
    .await?;
    let target = CliWorkbenchTarget::Acp { agent };
    let info = CliWorkbenchSession {
        id: session_id,
        project_id: scope.project_id().as_ref().to_owned(),
        directory,
        capabilities: capabilities(&target),
        target,
        acp_model_source: Some(options.model_source),
        acp_model: options.model.clone(),
        acp_native_selection: options.acp_native_selection.clone(),
        reasoning_effort: options.reasoning_effort,
        state: ProcessState::Ready,
        agent_activity: None,
        ssh_surface: None,
        recent_request_ids: Vec::new(),
    };
    publish(
        Session {
            scope,
            info,
            acp: Some(super::AcpSession { options, employee_scope: None }),
            turn: None,
            terminal: None,
            child_access: Some(child_access),
        },
        store,
        attempt.owner,
        attempt.generation,
        Some(anchor),
    )
    .map(|_| ())
}

async fn load_original(
    scope: ProjectScope,
    session_id: String,
    directory: String,
    agent: String,
    options: CliWorkbenchAcpOptions,
    anchor: WorkbenchAnchor,
) -> Result<Option<AcpNativeSelection>, WorkbenchReopenError> {
    use WorkbenchReopenError as ReopenError;
    Host::with_tenant_instance(scope.tenant_scope().clone(), directory.clone(), move || {
        Box::pin(async move {
            let result = async {
                let cwd = FsPath::new(&directory);
                if agent_project::instance::project()
                    .is_none_or(|project| project.id != scope.project_id().as_ref())
                    || !tokio::fs::canonicalize(cwd)
                        .await
                        .is_ok_and(|actual| actual.as_path() == cwd)
                {
                    return Err(ReopenError::AuthorizationRequired);
                }
                let profile =
                    Host::agent(&agent).await.ok_or(ReopenError::AuthorizationRequired)?;
                let config_agent_profile::AgentRuntime::Acp { backend } = profile.runtime else {
                    return Err(ReopenError::HistoryMismatch);
                };
                if backend != anchor.backend {
                    return Err(ReopenError::HistoryMismatch);
                }
                if !llm_runtime::acp::model_source::drivers::capabilities(&backend)
                    .contains(&AcpModelSourceCapability::Supported { source: options.model_source })
                {
                    return Err(ReopenError::Unsupported);
                }
                let mut request = GatewayChatStreamRequest {
                    session_id: Some(session_id.clone().into()),
                    agent: Some(agent),
                    acp_model_source: options.model_source,
                    model: options.model,
                    reasoning_effort: options.reasoning_effort,
                    options: Some(json!({"cwd": directory})),
                    ..Default::default()
                };
                if let Some(selection) = &options.acp_native_selection {
                    request
                        .set_acp_native_selection(Some(selection))
                        .map_err(|_| ReopenError::HistoryMismatch)?;
                }
                let binding = gateway_session::stream::prepare_gateway_agent_request::<Host>(
                    &mut request,
                    Some(false),
                )
                .await
                .map_err(|_| ReopenError::HistoryMismatch)?;
                if binding.acp_backend.as_deref() != Some(backend.as_str())
                    || request.acp_model_source != options.model_source
                {
                    return Err(ReopenError::HistoryMismatch);
                }
                let mut route = json!({
                    "agent": binding.agent, "acp_agent": backend, "cwd": directory,
                    "acp_model_source": request.acp_model_source, "full_access": false,
                });
                if let Some(selection) = &options.acp_native_selection {
                    route["acp_native_selection"] = json!(selection);
                }
                if let Some(effort) = request.reasoning_effort {
                    route["reasoning_effort"] = json!(effort);
                }
                let (model, provider, auth) = if options.model_source == AcpModelSource::CliLocal {
                    (
                        llm_runtime::prompt::acp_route_model(&route),
                        llm_runtime::stream::acp_route_provider_info(),
                        None,
                    )
                } else {
                    use crate::provider::provider;
                    let (provider_id, model_id) = binding
                        .model
                        .as_deref()
                        .and_then(|model| model.split_once('/'))
                        .ok_or(ReopenError::MissingHistory)?;
                    let model = provider::get_model(provider_id, model_id)
                        .await
                        .map_err(|_| ReopenError::AuthorizationRequired)?;
                    let connection = model.connection();
                    let info = if let Some(connection) = connection.as_ref() {
                        provider::get_provider_for_connection(provider_id, &connection.id).await
                    } else {
                        provider::get_provider(provider_id).await
                    }
                    .map_err(|_| ReopenError::AuthorizationRequired)?
                    .ok_or(ReopenError::AuthorizationRequired)?;
                    let auth = connection.is_none().then(|| agent_auth::get(provider_id)).flatten();
                    (model, info, auth)
                };
                llm_runtime::acp::session::close_logical_session(
                    scope.tenant_scope(),
                    &session_id,
                    &directory,
                )
                .await
                .map_err(|_| ReopenError::Busy)?;
                llm_runtime::acp::recovery::reopen_workbench_session::<
                    crate::session::llm::AcpRuntimeHost,
                >(
                    &session_id,
                    cwd,
                    &anchor,
                    options.model_source,
                    &model,
                    &provider,
                    auth.as_ref(),
                    &route,
                )
                .await
            }
            .await;
            Ok(result)
        })
    })
    .await
    .map_err(|_| ReopenError::AuthorizationRequired)?
}

pub(super) fn reopen_error(cause: WorkbenchReopenError) -> WorkbenchError {
    use WorkbenchReopenError::*;
    let (status, code, message) = match cause {
        Busy => (StatusCode::CONFLICT, ErrorCode::Busy, "ACP session is still active"),
        ShutdownUnconfirmed => {
            (StatusCode::LOCKED, ErrorCode::Busy, "ACP recovery process shutdown is unconfirmed")
        }
        MissingHistory => (StatusCode::NOT_FOUND, ErrorCode::NotFound, "ACP history is missing"),
        HistoryMismatch => (
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Unavailable,
            "ACP history identity or model changed",
        ),
        HistoryUnavailable => {
            (StatusCode::PRECONDITION_FAILED, ErrorCode::Unavailable, "ACP history is unavailable")
        }
        InstallationUnavailable => (
            StatusCode::FAILED_DEPENDENCY,
            ErrorCode::Unavailable,
            "ACP installation is unavailable",
        ),
        AuthorizationRequired => (
            StatusCode::FORBIDDEN,
            ErrorCode::Unauthorized,
            "ACP recovery authorization is unavailable",
        ),
        Unsupported => (
            StatusCode::NOT_IMPLEMENTED,
            ErrorCode::Unavailable,
            "ACP backend does not support loading history",
        ),
    };
    error(status, code, message)
}

fn publish(
    session: Session,
    store: Arc<RecoveryStore>,
    owner: AttemptOwner,
    generation: i64,
    anchor: Option<WorkbenchAnchor>,
) -> Result<(StatusCode, Json<CliWorkbenchSession>), WorkbenchError> {
    let mut workbench = WORKBENCH.lock();
    let info = session.info.clone();
    if let Some(previous) = workbench.sessions.get(&info.id) {
        if previous.scope != session.scope
            || previous.info.state != ProcessState::Disconnected
                && previous.info.state != ProcessState::Exited
        {
            return Err(unavailable());
        }
    } else if workbench.sessions.values().filter(|other| other.scope == session.scope).count()
        >= MAX_SESSIONS_PER_PROJECT
    {
        return Err(unavailable());
    }
    workbench.acp_recovery.insert(info.id.clone(), Tracked { store, owner, generation, anchor });
    workbench.sessions.insert(info.id.clone(), session);
    Ok((StatusCode::CREATED, Json(info)))
}

pub(super) fn unsupported_reason(
    error: &WorkbenchError,
    target: &RecoveryTarget,
) -> Option<Reason> {
    (error.0 == StatusCode::NOT_IMPLEMENTED && matches!(target, RecoveryTarget::Acp { .. }))
        .then_some(Reason::UnsupportedTarget)
}
