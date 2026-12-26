use std::{
    collections::HashSet,
    ffi::{CStr, c_char},
    future::Future,
    sync::{Arc, OnceLock},
};

use uuid::Uuid;
use vw_api_types::cli_workbench::{
    CliWorkbenchAgentActivity as Activity, CliWorkbenchRecovery,
    CliWorkbenchRecoveryAction as Action, CliWorkbenchRecoveryReason as Reason,
    CliWorkbenchRecoverySession, CliWorkbenchRecoveryStatus as Status,
};

use super::{
    recovery_store::{
        AttemptOutcome, AttemptOwner, ProcessIdentity, RecoveryAttempt, RecoveryLaunch,
        RecoveryRecord, RecoveryRequest, RecoveryState, RecoveryStore, RecoveryStoreError,
        RecoveryTarget,
    },
    terminal::{Authority, CodexConfirmation, Pty, process_identity},
    *,
};

#[derive(Default)]
pub(super) struct Supervisor {
    pub(super) gate: tokio::sync::Mutex<()>,
    journal: tokio::sync::OnceCell<Arc<RecoveryStore>>,
    identity: OnceLock<Option<HostIdentity>>,
    automatic_projects: Mutex<HashSet<ProjectScope>>,
}

pub(super) struct HostIdentity {
    pub(super) host: String,
    pub(super) owner: AttemptOwner,
    round: Uuid,
}

impl Supervisor {
    #[cfg(test)]
    pub(super) fn fixture(
        host: String,
        owner: AttemptOwner,
        store: Arc<RecoveryStore>,
    ) -> Arc<Self> {
        Arc::new(Self {
            identity: OnceLock::from(Some(HostIdentity { host, owner, round: Uuid::new_v4() })),
            journal: tokio::sync::OnceCell::new_with(Some(store)),
            ..Self::default()
        })
    }

    pub(super) fn identity(&self) -> Result<&HostIdentity, WorkbenchError> {
        self.identity.get_or_init(HostIdentity::current).as_ref().ok_or_else(unavailable)
    }

    pub(super) async fn journal(&self) -> Result<Arc<RecoveryStore>, WorkbenchError> {
        self.journal
            .get_or_try_init(|| {
                blocking(|| Ok(Arc::new(RecoveryStore::open_local().map_err(store_error)?)))
            })
            .await
            .cloned()
    }

    async fn records(&self, scope: &ProjectScope) -> Result<Vec<RecoveryRecord>, WorkbenchError> {
        let store = self.journal().await?;
        let scope = scope.clone();
        blocking(move || store.list(&scope).map_err(store_error)).await
    }

    async fn dispatch<F, Launch>(
        &self,
        scope: &ProjectScope,
        id: &str,
        directories: &HashSet<String>,
        request: RecoveryRequest,
        launch: Launch,
    ) -> Result<(), WorkbenchError>
    where
        Launch: FnOnce(Arc<RecoveryStore>, RecoveryRecord) -> F,
        F: Future<Output = Result<(), WorkbenchError>>,
    {
        let _gate = self.gate.lock().await;
        let identity = self.identity()?;
        let store = self.journal().await?;
        let (claim_store, claim_scope, claim_id) = (store.clone(), scope.clone(), id.to_owned());
        let (host, owner) = (identity.host.clone(), identity.owner);
        let Some(record) = blocking(move || {
            let mut record = claim_store.get(&claim_scope, &claim_id).map_err(store_error)?;
            if record.launch.host_id != host
                || !supports_recovery(&record.launch.target)
                || record.state == RecoveryState::Stopped
                || (record.reference.is_none()
                    && !record.launch.target.allows_unreferenced_recovery())
                || (matches!(request, RecoveryRequest::Automatic { .. })
                    && !record.can_recover_automatically())
            {
                return Ok(None);
            }
            if matches!(record.launch.target, RecoveryTarget::Acp { .. })
                && recovery_acp::attached(&claim_scope, &record)
            {
                return Ok(None);
            }
            if let Some(pty) = live_pty(&claim_scope, &record) {
                if request != RecoveryRequest::Manual
                    || record.state != RecoveryState::Starting
                    || pty.codex_confirmation() != Some(CodexConfirmation::Unavailable)
                {
                    return Ok(None);
                }
                terminal::stop_recovery_pty(&pty, false);
                record = claim_store.get(&claim_scope, &claim_id).map_err(store_error)?;
            }
            if let Some(attempt) = record.attempt {
                if !record_attempt_ended(&record, attempt, owner.boot_id) {
                    return Ok(None);
                }
                record = claim_store
                    .release_ended_attempt(&claim_scope, &claim_id, &host, attempt)
                    .map_err(store_error)?;
            }
            match claim_store.claim(&claim_scope, &record.session_id, &host, request, owner) {
                Ok(record) => Ok(Some(record)),
                Err(RecoveryStoreError::NotEligible) => Ok(None),
                Err(cause) => Err(store_error(cause)),
            }
        })
        .await?
        else {
            return Ok(());
        };

        let generation = record.attempt.expect("a successful claim owns an attempt").generation;
        let target = record.launch.target.clone();
        let reason = if !directories.contains(&record.launch.directory) {
            Some(Reason::DirectoryUnavailable)
        } else if !room(scope, id) {
            Some(Reason::Capacity)
        } else {
            match launch(store.clone(), record).await {
                Err(WorkbenchError(StatusCode::LOCKED, _)) => return Ok(()),
                Err(cause) => recovery_acp::unsupported_reason(&cause, &target)
                    .or_else(|| Some(launch_reason(&cause))),
                Ok(()) => None,
            }
        };
        if let Some(reason) = reason {
            let (scope, id) = (scope.clone(), id.to_owned());
            blocking(move || {
                store
                    .finish_with_reason(
                        &scope,
                        &id,
                        generation,
                        AttemptOutcome::Exited,
                        Some(reason),
                    )
                    .map_err(store_error)?;
                Ok(())
            })
            .await?;
        }
        Ok(())
    }
}

impl HostIdentity {
    fn current() -> Option<Self> {
        let host = kernel_uuid(c"kern.uuid")?;
        Some(Self {
            host: host.to_string(),
            owner: AttemptOwner {
                boot_id: kernel_uuid(c"kern.bootsessionuuid")?,
                gateway: process_identity(std::process::id())?,
            },
            round: Uuid::new_v4(),
        })
    }
}

fn kernel_uuid(name: &CStr) -> Option<Uuid> {
    let mut value = [0 as c_char; 64];
    let mut size = value.len();
    if unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            value.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    } != 0
        || size > value.len()
    {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(value.as_ptr().cast::<u8>(), size) };
    let value = CStr::from_bytes_with_nul(bytes).ok()?.to_str().ok()?;
    Uuid::parse_str(value).ok().filter(|id| !id.is_nil())
}

fn process_ended(process: ProcessIdentity) -> bool {
    if let Some(current) = process_identity(process.pid.get()) {
        current != process
    } else {
        i32::try_from(process.pid.get()).is_ok_and(pid_absent)
    }
}

fn pid_absent(pid: libc::pid_t) -> bool {
    unsafe {
        libc::kill(pid, 0) == -1
            && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
    }
}

fn attempt_ended(attempt: RecoveryAttempt, boot: Uuid) -> bool {
    attempt.owner.boot_id != boot
        || (process_ended(attempt.owner.gateway)
            && attempt.child.is_some_and(|child| {
                process_ended(child)
                    && i32::try_from(child.pid.get()).is_ok_and(|pid| pid > 1 && pid_absent(-pid))
            }))
}

fn record_attempt_ended(record: &RecoveryRecord, attempt: RecoveryAttempt, boot: Uuid) -> bool {
    attempt_ended(attempt, boot)
        || (matches!(record.launch.target, RecoveryTarget::Acp { .. })
            && ((record.acp_peer_closed && process_ended(attempt.owner.gateway))
                || attempt.child.is_some_and(|child| {
                    process_ended(child)
                        && i32::try_from(child.pid.get())
                            .is_ok_and(|pid| pid > 1 && pid_absent(-pid))
                })))
}

pub(super) fn routes<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new().route("/cli-workbench/recovery", get(query).post(apply))
}

#[derive(Deserialize)]
struct ProjectQuery {
    project: String,
}

async fn query(
    Extension(tenant): Extension<TenantScope>,
    Query(params): Query<ProjectQuery>,
    authority: Authority,
) -> Result<Json<CliWorkbenchRecovery>, WorkbenchError> {
    let Some(supervisor) = authority.recovery() else {
        return Ok(Json(CliWorkbenchRecovery {
            supported_targets: Vec::new(),
            sessions: Vec::new(),
        }));
    };
    let scope = project_scope(tenant, params.project)?;
    let directories = project_directories(&scope).await?;
    snapshot(&supervisor, &scope, directories).await.map(Json)
}

async fn apply(
    Extension(tenant): Extension<TenantScope>,
    Query(params): Query<ProjectQuery>,
    authority: Authority,
    Json(action): Json<Action>,
) -> Result<Json<CliWorkbenchRecovery>, WorkbenchError> {
    let supervisor = authority.recovery().ok_or_else(unavailable)?;
    let scope = project_scope(tenant, params.project)?;
    let directories = project_directories(&scope).await?;
    chatgpt::spawn_with_local(async move {
        let identity = supervisor.identity()?;
        let request = match &action {
            Action::DisableAutomatic { session_id } => {
                let _gate = supervisor.gate.lock().await;
                authority.require()?;
                let store = supervisor.journal().await?;
                let disable_scope = scope.clone();
                let id = session_id.clone();
                blocking(move || {
                    store.disable_auto_resume(&disable_scope, &id).map_err(store_error)
                })
                .await?;
                return snapshot(&supervisor, &scope, directories).await.map(Json);
            }
            Action::Automatic => RecoveryRequest::Automatic { round: identity.round },
            Action::Retry { .. } => RecoveryRequest::Manual,
        };
        let candidates = match action {
            Action::Automatic => {
                let records = supervisor.records(&scope).await?;
                let first_request = supervisor.automatic_projects.lock().insert(scope.clone());
                if !first_request {
                    return snapshot(&supervisor, &scope, directories).await.map(Json);
                }
                records
                    .into_iter()
                    .filter(|record| {
                        record.can_recover_automatically()
                            && supports_recovery(&record.launch.target)
                            && record.launch.host_id == identity.host
                    })
                    .map(|record| record.session_id)
                    .collect()
            }
            Action::Retry { session_id } => vec![session_id],
            Action::DisableAutomatic { .. } => unreachable!(),
        };
        for (index, id) in candidates.into_iter().enumerate() {
            if index > 0 {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            let launch_scope = scope.clone();
            let authority = authority.clone();
            let host = identity.host.as_str();
            authority.require()?;
            let result = supervisor
                .dispatch(&scope, &id, &directories, request, move |store, record| async move {
                    match record.launch.target {
                        RecoveryTarget::Acp { .. } => {
                            recovery_acp::reopen(launch_scope, store, record, authority).await
                        }
                        RecoveryTarget::NativeAgy => terminal::start_agy_recovery(
                            launch_scope,
                            store,
                            record,
                            host,
                            false,
                            authority,
                        )
                        .await
                        .map(|_| ()),
                        RecoveryTarget::NativeCli { .. } => terminal::start_extra_native_recovery(
                            launch_scope,
                            store,
                            record,
                            host,
                            false,
                            authority,
                        )
                        .await
                        .map(|_| ()),
                        _ => terminal::start_codex_recovery(
                            launch_scope,
                            store,
                            record,
                            host,
                            false,
                            authority,
                        )
                        .await
                        .map(|_| ()),
                    }
                })
                .await;
            match result {
                Err(WorkbenchError(StatusCode::CONFLICT, _))
                    if matches!(request, RecoveryRequest::Automatic { .. }) => {}
                outcome => outcome?,
            }
        }
        snapshot(&supervisor, &scope, directories).await.map(Json)
    })
    .await
    .map_err(|_| unavailable())?
}

async fn project_directories(scope: &ProjectScope) -> Result<HashSet<String>, WorkbenchError> {
    let project = gateway_project::load_project(scope).await.map_err(|_| not_found())?;
    blocking(move || {
        Ok(std::iter::once(project.worktree)
            .chain(project.sandboxes)
            .filter_map(|root| FsPath::new(&root).canonicalize().ok().filter(|path| path.is_dir()))
            .filter_map(|path| path.into_os_string().into_string().ok())
            .collect())
    })
    .await
}

async fn snapshot(
    supervisor: &Supervisor,
    scope: &ProjectScope,
    directories: HashSet<String>,
) -> Result<CliWorkbenchRecovery, WorkbenchError> {
    let identity =
        supervisor.identity().ok().map(|identity| (identity.host.clone(), identity.owner.boot_id));
    let records = supervisor.records(scope).await?;
    #[cfg(target_arch = "aarch64")]
    let managed_targets = if identity.is_some() && !directories.is_empty() {
        terminal::managed_recovery_targets(scope, &directories).await
    } else {
        Vec::new()
    };
    let acp_targets = if identity.is_some() {
        recovery_acp::supported_targets(scope, &directories).await
    } else {
        Vec::new()
    };
    let scope = scope.clone();
    blocking(move || {
        let mut supported_targets = Vec::new();
        if identity.is_some()
            && gateway_agent_apps::launch::workbench_supports_codex_recovery(
                &scope,
                directories.iter().map(FsPath::new),
            )
        {
            supported_targets.push(codex());
        }
        if identity.is_some()
            && gateway_agent_apps::launch::workbench_supports_agy_recovery(
                &scope,
                directories.iter().map(FsPath::new),
            )
        {
            supported_targets.push(agy());
        }
        if identity.is_some() {
            for &app_id in gateway_agent_apps::launch::RECOVERABLE_EXTRA_NATIVE_CLIS {
                if gateway_agent_apps::launch::workbench_supports_extra_native_recovery(
                    &scope,
                    app_id,
                    directories.iter().map(FsPath::new),
                ) {
                    supported_targets
                        .push(CliWorkbenchTarget::NativeCli { app_id: app_id.to_owned() });
                }
            }
        }
        #[cfg(target_arch = "aarch64")]
        let supported_targets: Vec<_> =
            supported_targets.into_iter().chain(managed_targets).collect();
        let supported_targets = supported_targets.into_iter().chain(acp_targets).collect();
        let sessions = records
            .into_iter()
            .map(|record| {
                let (status, reason) = status(
                    &scope,
                    &record,
                    identity.as_ref().map(|(host, boot)| (host.as_str(), *boot)),
                    &directories,
                );
                let (acp_model_source, acp_model, acp_native_selection, reasoning_effort) =
                    match &record.launch.target {
                        RecoveryTarget::Acp { options, .. } => (
                            Some(options.model_source),
                            options.model.clone(),
                            options.acp_native_selection.clone(),
                            options.reasoning_effort,
                        ),
                        _ => (None, None, None, None),
                    };
                let automatic_attempts_exhausted = record.automatic_attempts_exhausted();
                CliWorkbenchRecoverySession {
                    id: record.session_id,
                    project_id: scope.project_id().as_ref().to_owned(),
                    directory: record.launch.directory,
                    target: target_info(record.launch.target),
                    acp_model_source,
                    acp_model,
                    acp_native_selection,
                    reasoning_effort,
                    auto_resume: record.auto_resume,
                    automatic_attempts_exhausted,
                    status,
                    previous_turn_interrupted: record.previous_turn_interrupted
                        || (matches!(
                            status,
                            Status::Ready | Status::WaitingForProcess | Status::Unavailable
                        ) && (!record.reopened || acp_model_source.is_some())
                            && matches!(
                                record.activity,
                                Some(Activity::Working | Activity::NeedsInput)
                            )),
                    reason,
                }
            })
            .collect();
        Ok(CliWorkbenchRecovery { supported_targets, sessions })
    })
    .await
}

fn status(
    scope: &ProjectScope,
    record: &RecoveryRecord,
    identity: Option<(&str, Uuid)>,
    directories: &HashSet<String>,
) -> (Status, Option<Reason>) {
    if record.state == RecoveryState::Stopped {
        return (Status::Stopped, None);
    }
    let Some((_, boot)) = identity.filter(|(host, _)| record.launch.host_id == *host) else {
        return (Status::Unavailable, Some(Reason::DifferentHost));
    };
    if !supports_recovery(&record.launch.target) {
        return (Status::Unavailable, Some(Reason::UnsupportedTarget));
    }
    if matches!(record.launch.target, RecoveryTarget::Acp { .. })
        && recovery_acp::attached(scope, record)
    {
        return (if record.reopened { Status::Reopened } else { Status::Attached }, None);
    }
    if let Some(pty) = live_pty(scope, record) {
        return match record.state {
            RecoveryState::Starting
                if pty.codex_confirmation() == Some(CodexConfirmation::Unavailable) =>
            {
                (Status::Unavailable, Some(Reason::ConfirmationUnavailable))
            }
            RecoveryState::Starting if record.reference.is_none() => (Status::Attached, None),
            RecoveryState::Starting => (Status::Starting, None),
            _ if record.reopened => (Status::Reopened, None),
            _ => (Status::Attached, None),
        };
    }
    if record.attempt.is_some_and(|attempt| !record_attempt_ended(record, attempt, boot)) {
        return (Status::WaitingForProcess, None);
    }
    if !directories.contains(&record.launch.directory) {
        return (Status::Unavailable, Some(Reason::DirectoryUnavailable));
    }
    if let Some(reason) = record.reason {
        return (Status::Unavailable, Some(reason));
    }
    if record.reference.is_none() && !record.launch.target.allows_unreferenced_recovery() {
        return (Status::Unavailable, Some(Reason::MissingReference));
    }
    (Status::Ready, None)
}

fn live_pty(scope: &ProjectScope, record: &RecoveryRecord) -> Option<Arc<Pty>> {
    let attempt = record.attempt?;
    WORKBENCH.lock().session_mut(scope, &record.session_id).ok()?.terminal.clone().filter(|pty| {
        pty.recovery_generation() == Some(attempt.generation)
            && pty.exit_status().is_ok_and(|status| status.is_none())
    })
}

fn room(scope: &ProjectScope, id: &str) -> bool {
    let workbench = WORKBENCH.lock();
    let previous = workbench.sessions.get(id);
    if let Some(previous) = previous {
        return &previous.scope == scope
            && if previous.acp.is_some() {
                previous.turn.is_none()
                    && matches!(
                        previous.info.state,
                        ProcessState::Exited | ProcessState::Disconnected
                    )
            } else {
                previous
                    .terminal
                    .as_ref()
                    .is_some_and(|pty| pty.exit_status().is_ok_and(|status| status.is_some()))
            };
    }
    workbench.sessions.values().filter(|session| &session.scope == scope).count()
        < MAX_SESSIONS_PER_PROJECT
}

pub(super) async fn start(
    scope: ProjectScope,
    id: String,
    directory: String,
    target: CliWorkbenchTarget,
    continue_latest: bool,
    authority: Authority,
) -> Result<(StatusCode, Json<CliWorkbenchSession>), WorkbenchError> {
    let target = match target {
        CliWorkbenchTarget::NativeCli { app_id } if app_id == "codex" => {
            RecoveryTarget::NativeCodex
        }
        CliWorkbenchTarget::NativeCli { app_id } if app_id == "agy" => RecoveryTarget::NativeAgy,
        CliWorkbenchTarget::NativeCli { app_id }
            if gateway_agent_apps::launch::RECOVERABLE_EXTRA_NATIVE_CLIS
                .contains(&app_id.as_str()) =>
        {
            RecoveryTarget::NativeCli { app_id }
        }
        #[cfg(target_arch = "aarch64")]
        CliWorkbenchTarget::ManagedCodex { model } if !continue_latest => {
            RecoveryTarget::ManagedCodex { model }
        }
        _ => return Err(unavailable()),
    };
    let supervisor = authority.recovery().ok_or_else(unavailable)?;
    chatgpt::spawn_with_local(async move {
        let _gate = supervisor.gate.lock().await;
        authority.require()?;
        if !room(&scope, &id) {
            return Err(unavailable());
        }
        let store = supervisor.journal().await?;
        let identity = supervisor.identity()?;
        let launch_target = target.clone();
        let launch = RecoveryLaunch { host_id: identity.host.clone(), directory, target };
        let (create_store, create_scope, create_id, owner) =
            (store.clone(), scope.clone(), id.clone(), identity.owner);
        let record = blocking(move || {
            create_store.create(&create_scope, &create_id, launch, true, owner).map_err(store_error)
        })
        .await?;
        let generation = record.attempt.expect("a new record owns an attempt").generation;
        let launched = match launch_target {
            RecoveryTarget::NativeAgy => {
                terminal::start_agy_recovery(
                    scope.clone(),
                    store.clone(),
                    record,
                    &identity.host,
                    continue_latest,
                    authority,
                )
                .await
            }
            RecoveryTarget::NativeCli { .. } => {
                terminal::start_extra_native_recovery(
                    scope.clone(),
                    store.clone(),
                    record,
                    &identity.host,
                    continue_latest,
                    authority,
                )
                .await
            }
            _ => {
                terminal::start_codex_recovery(
                    scope.clone(),
                    store.clone(),
                    record,
                    &identity.host,
                    continue_latest,
                    authority,
                )
                .await
            }
        };
        match launched {
            Ok(session) => Ok(session),
            Err(cause) => {
                let reason = launch_reason(&cause);
                blocking(move || {
                    store
                        .finish_with_reason(
                            &scope,
                            &id,
                            generation,
                            AttemptOutcome::Exited,
                            Some(reason),
                        )
                        .map_err(store_error)
                })
                .await?;
                Err(cause)
            }
        }
    })
    .await
    .map_err(|_| unavailable())?
}

pub(super) async fn stop(
    authority: &Authority,
    scope: &ProjectScope,
    id: &str,
) -> Result<Option<CliWorkbenchSession>, WorkbenchError> {
    let Some(supervisor) = authority.recovery() else { return Ok(None) };
    {
        let mut workbench = WORKBENCH.lock();
        if let Ok(session) = workbench.session_mut(scope, id)
            && session.terminal.as_ref().and_then(|pty| pty.recovery_generation()).is_none()
            && !workbench.acp_recovery.contains_key(id)
        {
            return Ok(None);
        }
    }
    let (scope, id, authority) = (scope.clone(), id.to_owned(), authority.clone());
    tokio::spawn(async move {
        let _gate = supervisor.gate.lock().await;
        authority.require()?;
        let store = supervisor.journal().await?;
        let (stop_scope, stop_id) = (scope.clone(), id.clone());
        let identity = supervisor
            .identity()
            .ok()
            .map(|identity| (identity.host.clone(), identity.owner.boot_id));
        let Some(record) = blocking(move || {
            let record = match store.stop(&stop_scope, &stop_id) {
                Ok(record) => record,
                Err(RecoveryStoreError::NotFound) => return Ok(None),
                Err(cause) => return Err(store_error(cause)),
            };
            if let Some((host, boot)) = identity
                && record.launch.host_id == host
                && let Some(attempt) =
                    record.attempt.filter(|attempt| record_attempt_ended(&record, *attempt, boot))
            {
                let _ = store.release_ended_attempt(&stop_scope, &stop_id, &host, attempt);
            }
            Ok(Some(record))
        })
        .await?
        else {
            return Ok(None);
        };
        let info = match WORKBENCH.lock().session_mut(&scope, &id) {
            Ok(session) if session.acp.is_some() => stop_acp(session, id),
            Ok(session) => terminal::stop(session),
            Err(_) => session_info(
                &scope,
                id,
                record.launch.directory,
                target_info(record.launch.target),
                ProcessState::Exited,
            ),
        };
        Ok(Some(info))
    })
    .await
    .map_err(|_| unavailable())?
}

#[derive(Clone)]
pub(super) struct TrackedAttempt {
    scope: ProjectScope,
    id: String,
    store: Arc<RecoveryStore>,
    attempt: RecoveryAttempt,
}

impl TrackedAttempt {
    pub(super) fn new(
        scope: ProjectScope,
        id: String,
        store: Arc<RecoveryStore>,
        attempt: RecoveryAttempt,
    ) -> Self {
        Self { scope, id, store, attempt }
    }

    pub(super) fn generation(&self) -> i64 {
        self.attempt.generation
    }

    pub(super) fn observe(&self, activity: Activity) -> bool {
        journal_handled(self.store.observe_activity(
            &self.scope,
            &self.id,
            self.attempt.generation,
            activity,
        ))
    }

    pub(super) fn finish(&self, shutdown: bool, confirmation: Option<CodexConfirmation>) -> bool {
        let Ok(record) = self.store.get(&self.scope, &self.id) else { return false };
        if record.attempt.is_none_or(|attempt| attempt.generation != self.attempt.generation) {
            return true;
        }
        if record.state == RecoveryState::Stopped {
            return journal_handled(self.store.release_ended_attempt(
                &self.scope,
                &self.id,
                &record.launch.host_id,
                record.attempt.expect("checked attempt"),
            ));
        }
        let active = matches!(record.activity, Some(Activity::Working | Activity::NeedsInput));
        let outcome =
            if shutdown || active { AttemptOutcome::Interrupted } else { AttemptOutcome::Exited };
        let reason = (record.state == RecoveryState::Starting && record.reference.is_some())
            .then_some(Reason::ConfirmationUnavailable);
        if reason.is_some() || confirmation == Some(CodexConfirmation::Unavailable) {
            return journal_handled(self.store.finish_with_reason(
                &self.scope,
                &self.id,
                self.attempt.generation,
                outcome,
                reason.or(Some(Reason::ConfirmationUnavailable)),
            ));
        }
        journal_handled(self.store.finish(&self.scope, &self.id, self.attempt.generation, outcome))
    }
}

pub(super) fn publish(
    tracked: &TrackedAttempt,
    directory: String,
    target: CliWorkbenchTarget,
    pty: Arc<Pty>,
    child_access: Option<child_access::ChildAccess>,
    authority: &Authority,
) -> Result<(StatusCode, Json<CliWorkbenchSession>), WorkbenchError> {
    authority.require()?;
    let mut workbench = WORKBENCH.lock();
    if let Some(previous) = workbench.sessions.get(&tracked.id) {
        if previous.scope != tracked.scope
            || !previous
                .terminal
                .as_ref()
                .is_some_and(|pty| pty.exit_status().is_ok_and(|status| status.is_some()))
        {
            return Err(unavailable());
        }
    } else if workbench.sessions.values().filter(|session| session.scope == tracked.scope).count()
        >= MAX_SESSIONS_PER_PROJECT
    {
        return Err(unavailable());
    }
    let info =
        session_info(&tracked.scope, tracked.id.clone(), directory, target, ProcessState::Running);
    workbench
        .deliveries
        .retain(|_, delivery| delivery.updates.borrow().id.target_session_id != tracked.id);
    workbench.sessions.insert(
        tracked.id.clone(),
        Session {
            scope: tracked.scope.clone(),
            info: info.clone(),
            acp: None,
            turn: None,
            terminal: Some(pty),
            child_access,
        },
    );
    Ok((StatusCode::CREATED, Json(info)))
}

fn session_info(
    scope: &ProjectScope,
    id: String,
    directory: String,
    target: CliWorkbenchTarget,
    state: ProcessState,
) -> CliWorkbenchSession {
    CliWorkbenchSession {
        id,
        project_id: scope.project_id().as_ref().to_owned(),
        directory,
        capabilities: capabilities(&target),
        agent_activity: None,
        ssh_surface: None,
        recent_request_ids: Vec::new(),
        target,
        acp_model_source: None,
        acp_model: None,
        acp_native_selection: None,
        reasoning_effort: None,
        state,
    }
}

fn supports_recovery(target: &RecoveryTarget) -> bool {
    match target {
        RecoveryTarget::NativeCodex | RecoveryTarget::NativeAgy | RecoveryTarget::Acp { .. } => {
            true
        }
        RecoveryTarget::NativeCli { app_id } => {
            gateway_agent_apps::launch::RECOVERABLE_EXTRA_NATIVE_CLIS.contains(&app_id.as_str())
        }
        RecoveryTarget::ManagedCodex { .. } => cfg!(target_arch = "aarch64"),
    }
}

fn target_info(target: RecoveryTarget) -> CliWorkbenchTarget {
    match target {
        RecoveryTarget::NativeCodex => codex(),
        RecoveryTarget::NativeAgy => agy(),
        RecoveryTarget::NativeCli { app_id } => CliWorkbenchTarget::NativeCli { app_id },
        RecoveryTarget::ManagedCodex { model } => CliWorkbenchTarget::ManagedCodex { model },
        RecoveryTarget::Acp { agent, .. } => CliWorkbenchTarget::Acp { agent },
    }
}

fn codex() -> CliWorkbenchTarget {
    CliWorkbenchTarget::NativeCli { app_id: "codex".into() }
}

fn agy() -> CliWorkbenchTarget {
    CliWorkbenchTarget::NativeCli { app_id: "agy".into() }
}

fn journal_handled(result: Result<RecoveryRecord, RecoveryStoreError>) -> bool {
    matches!(result, Ok(_) | Err(RecoveryStoreError::StaleAttempt | RecoveryStoreError::NotFound))
}

fn launch_reason(error: &WorkbenchError) -> Reason {
    match (error.0, error.1.code) {
        (StatusCode::GONE, _) => Reason::DirectoryUnavailable,
        (_, ErrorCode::Unauthorized | ErrorCode::AwaitingApproval) => Reason::AuthorizationRequired,
        (StatusCode::NOT_FOUND, _) => Reason::MissingHistory,
        (StatusCode::FAILED_DEPENDENCY, _) => Reason::InstallationUnavailable,
        (StatusCode::NOT_IMPLEMENTED, _) => Reason::HookUnavailable,
        (StatusCode::UNPROCESSABLE_ENTITY, _) => Reason::HistoryMismatch,
        (StatusCode::PRECONDITION_FAILED, _) => Reason::HistoryUnavailable,
        (_, ErrorCode::RequestConflict) => Reason::ReferenceInUse,
        _ => Reason::LaunchFailed,
    }
}

pub(super) fn store_error(cause: RecoveryStoreError) -> WorkbenchError {
    match cause {
        RecoveryStoreError::NotFound => not_found(),
        RecoveryStoreError::Conflict | RecoveryStoreError::StaleAttempt => error(
            StatusCode::CONFLICT,
            ErrorCode::RequestConflict,
            "workbench recovery already has an active attempt",
        ),
        _ => unavailable(),
    }
}

pub(super) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, WorkbenchError> + Send + 'static,
) -> Result<T, WorkbenchError> {
    tokio::task::spawn_blocking(work).await.map_err(|_| unavailable())?
}

#[cfg(test)]
#[path = "recovery_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "recovery_acp_tests.rs"]
mod acp_tests;
