use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use vw_agent_apps::apps::launch::workbench_pty::{
    ProgramStatus, PtyOutput, PtySize, WorkbenchPty,
    pty_host::{HostedPty, PtyHostClient},
};
use vw_api_types::cli_workbench::{
    CLI_WORKBENCH_MAX_TERMINAL_INPUT, CliWorkbenchAgentActivity, CliWorkbenchTerminalInput,
    CliWorkbenchTerminalOutput,
};

use super::*;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[path = "managed_codex.rs"]
mod managed_codex;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(in super::super) use managed_codex::supported_targets as managed_recovery_targets;

#[cfg(target_os = "macos")]
#[path = "agy_resume.rs"]
mod agy_resume;
#[cfg(target_os = "macos")]
#[path = "codex_resume.rs"]
mod codex_resume;
#[cfg(target_os = "macos")]
#[path = "kimi_resume.rs"]
mod kimi_resume;
#[cfg(target_os = "macos")]
pub(in super::super) use codex_resume::{Confirmation as CodexConfirmation, process_identity};

const MAX_OUTPUT_WAIT_MS: u64 = 15_000;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct HostedSessionMetadata {
    scope: ProjectScope,
    directory: String,
    target: CliWorkbenchTarget,
    #[serde(default)]
    ssh_surface: Option<SshSessionSurface>,
    #[cfg(target_os = "macos")]
    #[serde(default)]
    child_identity: Option<super::super::recovery_store::ProcessIdentity>,
    #[serde(default)]
    child_access: Option<child_access::ChildAccessRebind>,
    #[cfg(target_os = "macos")]
    #[serde(default)]
    recovery: Option<HostedRecoveryMetadata>,
}

#[cfg(target_os = "macos")]
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct HostedRecoveryMetadata {
    generation: i64,
    #[serde(default)]
    app_id: Option<String>,
    #[serde(default)]
    capture: Option<HostedRuntimeCapture>,
}

#[cfg(target_os = "macos")]
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum HostedRuntimeCapture {
    Agy { history_root: std::path::PathBuf, installation_id: String },
    Kimi { history_root: std::path::PathBuf, installation_id: String },
}

enum PtyProcess {
    InProcess(WorkbenchPty),
    Hosted(Arc<HostedPty>),
}

impl PtyProcess {
    fn is_hosted(&self) -> bool {
        matches!(self, Self::Hosted(_))
    }

    #[cfg(any(test, target_os = "macos"))]
    fn pid(&self) -> u32 {
        match self {
            Self::InProcess(pty) => pty.pid(),
            Self::Hosted(pty) => pty.pid(),
        }
    }

    fn exit_status(&self) -> io::Result<Option<std::process::ExitStatus>> {
        match self {
            Self::InProcess(pty) => pty.exit_status(),
            Self::Hosted(pty) => pty.exit_status(),
        }
    }

    fn program_status(&self, app_id: &str) -> Option<ProgramStatus> {
        match self {
            Self::InProcess(pty) => pty.program_status(app_id),
            Self::Hosted(pty) => pty.program_status(app_id),
        }
    }

    #[cfg(target_os = "macos")]
    fn terminal_title(&self) -> Option<String> {
        match self {
            Self::InProcess(pty) => pty.terminal_title(),
            Self::Hosted(pty) => pty.terminal_title(),
        }
    }

    fn stop(&self) -> io::Result<std::process::ExitStatus> {
        match self {
            Self::InProcess(pty) => pty.stop(),
            Self::Hosted(pty) => pty.stop(),
        }
    }

    fn remove_hosted(&self) {
        if let Self::Hosted(pty) = self {
            let _ = pty.remove();
        }
    }
}

#[cfg(target_os = "macos")]
enum NativeCapture {
    Codex(codex_resume::Capture),
    Agy(agy_resume::Capture),
    Kimi(kimi_resume::Capture),
}

#[cfg(target_os = "macos")]
impl NativeCapture {
    fn status(&self) -> CodexConfirmation {
        match self {
            Self::Codex(capture) => capture.status(),
            Self::Agy(capture) => capture.status(),
            Self::Kimi(capture) => capture.status(),
        }
    }

    fn needs_runtime_poll(&self) -> bool {
        matches!(self, Self::Agy(_) | Self::Kimi(_))
    }

    fn poll_runtime(&mut self) {
        match self {
            Self::Agy(capture) => capture.poll(),
            Self::Kimi(capture) => capture.poll(),
            Self::Codex(_) => {}
        }
    }
}

pub(in super::super) type RefreshStatusOutcome =
    io::Result<(Option<std::process::ExitStatus>, Option<CliWorkbenchAgentActivity>)>;

pub(in super::super) struct Pty {
    process: PtyProcess,
    gateway_id: Option<uuid::Uuid>,
    detached: AtomicBool,
    ipc_failures: std::sync::atomic::AtomicU32,
    ipc_disconnected: AtomicBool,
    #[cfg(all(test, target_os = "macos"))]
    pub(in super::super) supervision_cycle: tokio::sync::Notify,
    #[cfg(all(test, target_os = "macos"))]
    pub(in super::super) input_writes: std::sync::atomic::AtomicUsize,
    updates: watch::Sender<u64>,
    input: tokio::sync::Mutex<()>,
    #[cfg(target_os = "macos")]
    native_capture: parking_lot::Mutex<Option<NativeCapture>>,
    #[cfg(target_os = "macos")]
    needs_capture_poll: bool,
    #[cfg(target_os = "macos")]
    recovery_app_id: Option<String>,
    #[cfg(target_os = "macos")]
    recovery: Option<recovery::TrackedAttempt>,
}

impl Pty {
    fn new(
        process: PtyProcess,
        gateway_id: Option<uuid::Uuid>,
        #[cfg(target_os = "macos")] native_capture: Option<NativeCapture>,
        #[cfg(target_os = "macos")] recovery_app_id: Option<String>,
        #[cfg(target_os = "macos")] recovery: Option<recovery::TrackedAttempt>,
    ) -> Arc<Self> {
        let (updates, _) = watch::channel(0_u64);
        if let PtyProcess::InProcess(local) = &process {
            let signal = updates.clone();
            local.set_notifier(move || {
                signal.send_modify(|revision| *revision = revision.wrapping_add(1));
            });
        }
        #[cfg(target_os = "macos")]
        let needs_capture_poll =
            native_capture.as_ref().is_some_and(NativeCapture::needs_runtime_poll);
        Arc::new(Self {
            process,
            gateway_id,
            detached: AtomicBool::new(false),
            ipc_failures: Default::default(),
            ipc_disconnected: AtomicBool::new(false),
            #[cfg(all(test, target_os = "macos"))]
            supervision_cycle: Default::default(),
            #[cfg(all(test, target_os = "macos"))]
            input_writes: Default::default(),
            updates,
            input: Default::default(),
            #[cfg(target_os = "macos")]
            native_capture: parking_lot::Mutex::new(native_capture),
            #[cfg(target_os = "macos")]
            needs_capture_poll,
            #[cfg(target_os = "macos")]
            recovery_app_id,
            #[cfg(target_os = "macos")]
            recovery,
        })
    }

    pub(in super::super) fn is_hosted(&self) -> bool {
        self.process.is_hosted()
    }

    pub(in super::super) fn is_ipc_disconnected(&self) -> bool {
        self.ipc_disconnected.load(Ordering::Relaxed)
    }

    fn map_program_status(status: ProgramStatus) -> CliWorkbenchAgentActivity {
        match status {
            ProgramStatus::Idle => CliWorkbenchAgentActivity::Idle,
            ProgramStatus::Working => CliWorkbenchAgentActivity::Working,
            ProgramStatus::Blocked => CliWorkbenchAgentActivity::NeedsInput,
        }
    }

    pub(in super::super) fn query_status(&self, app_id: Option<&str>) -> RefreshStatusOutcome {
        match &self.process {
            PtyProcess::InProcess(pty) => {
                let exit = pty.exit_status()?;
                let activity = if exit.is_none() {
                    app_id.and_then(|id| pty.program_status(id)).map(Self::map_program_status)
                } else {
                    None
                };
                Ok((exit, activity))
            }
            PtyProcess::Hosted(hosted) => {
                if let Some(exit) = hosted.cached_exit_status() {
                    return Ok((Some(exit), None));
                }
                let status = hosted.status(app_id)?;
                let exit = status.exit_status();
                let activity = if exit.is_none() {
                    status.program_status().map(Self::map_program_status)
                } else {
                    None
                };
                Ok((exit, activity))
            }
        }
    }

    pub(in super::super) fn apply_refresh_outcome(
        &self,
        state: &mut ProcessState,
        agent_activity: &mut Option<CliWorkbenchAgentActivity>,
        outcome: RefreshStatusOutcome,
    ) -> bool {
        const TRANSIENT_FAILURE_THRESHOLD: u32 = 3;

        match outcome {
            Ok((Some(_), _)) => {
                self.ipc_failures.store(0, Ordering::Relaxed);
                self.ipc_disconnected.store(false, Ordering::Relaxed);
                *state = ProcessState::Exited;
                *agent_activity = None;
                true
            }
            Ok((None, activity)) => {
                self.ipc_failures.store(0, Ordering::Relaxed);
                if self.ipc_disconnected.swap(false, Ordering::Relaxed)
                    && *state == ProcessState::Disconnected
                {
                    *state = ProcessState::Running;
                }
                *agent_activity = (*state == ProcessState::Running).then_some(activity).flatten();
                matches!(*state, ProcessState::Exited | ProcessState::Disconnected)
                    && !self.is_hosted()
            }
            Err(err) => {
                if !self.is_hosted() {
                    *state = ProcessState::Disconnected;
                    *agent_activity = None;
                    return true;
                }
                if err.kind() == io::ErrorKind::NotFound {
                    self.ipc_disconnected.store(true, Ordering::Relaxed);
                    *state = ProcessState::Disconnected;
                    *agent_activity = None;
                    return true;
                }
                let failures = self.ipc_failures.fetch_add(1, Ordering::Relaxed) + 1;
                if failures >= TRANSIENT_FAILURE_THRESHOLD {
                    self.ipc_disconnected.store(true, Ordering::Relaxed);
                    *state = ProcessState::Disconnected;
                    *agent_activity = None;
                }
                false
            }
        }
    }

    pub(in super::super) fn exit_status(&self) -> io::Result<Option<std::process::ExitStatus>> {
        self.process.exit_status()
    }

    #[cfg(target_os = "macos")]
    pub(in super::super) fn recovery_generation(&self) -> Option<i64> {
        self.recovery.as_ref().map(recovery::TrackedAttempt::generation)
    }

    #[cfg(target_os = "macos")]
    pub(in super::super) fn codex_confirmation(&self) -> Option<CodexConfirmation> {
        let status = self.native_capture.lock().as_ref()?.status();
        match (status, self.process.exit_status()) {
            (CodexConfirmation::Starting, Ok(Some(_)) | Err(_)) => {
                Some(CodexConfirmation::Unavailable)
            }
            _ => Some(status),
        }
    }

    pub(in super::super) fn agent_activity(
        &self,
        app_id: &str,
    ) -> Option<CliWorkbenchAgentActivity> {
        self.process.program_status(app_id).map(Self::map_program_status)
    }

    #[cfg(target_os = "macos")]
    fn supervision_poll(&self) -> RefreshStatusOutcome {
        match &self.process {
            PtyProcess::InProcess(_) => {
                let exit = self.exit_status()?;
                let activity = if exit.is_none() { self.recovery_activity() } else { None };
                Ok((exit, activity))
            }
            PtyProcess::Hosted(hosted) => {
                if let Some(exit) = hosted.cached_exit_status() {
                    return Ok((Some(exit), None));
                }
                let status = hosted.status(self.recovery_app_id.as_deref())?;
                let exit = status.exit_status();
                let activity = if exit.is_none() {
                    if self.recovery_app_id.is_some() {
                        status.program_status().map(Self::map_program_status)
                    } else {
                        status.terminal_title.as_deref().and_then(Self::parse_codex_title_activity)
                    }
                } else {
                    None
                };
                Ok((exit, activity))
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn recovery_activity(&self) -> Option<CliWorkbenchAgentActivity> {
        if let Some(app_id) = self.recovery_app_id.as_deref() {
            self.agent_activity(app_id)
        } else {
            self.codex_recovery_activity()
        }
    }

    #[cfg(target_os = "macos")]
    fn codex_recovery_activity(&self) -> Option<CliWorkbenchAgentActivity> {
        let title = self.process.terminal_title()?;
        Self::parse_codex_title_activity(&title)
    }

    #[cfg(target_os = "macos")]
    fn parse_codex_title_activity(title: &str) -> Option<CliWorkbenchAgentActivity> {
        use CliWorkbenchAgentActivity::{Idle, NeedsInput, Working};

        title.split_whitespace().next()?;
        if title.contains("Action Required") {
            Some(NeedsInput)
        } else if title
            .split_whitespace()
            .any(|part| matches!(part, "⠋" | "⠙" | "⠹" | "⠸" | "⠼" | "⠴" | "⠦" | "⠧" | "⠇" | "⠏"))
        {
            Some(Working)
        } else {
            Some(Idle)
        }
    }
}

pub(in super::super) async fn start(
    scope: ProjectScope,
    directory: String,
    id: String,
    target: CliWorkbenchTarget,
    ssh_surface: Option<SshSessionSurface>,
    initial_prompt: Option<String>,
    continue_latest: bool,
    authority: Authority,
) -> Result<(StatusCode, Json<CliWorkbenchSession>), WorkbenchError> {
    let child_access = if matches!(
        &target,
        CliWorkbenchTarget::NativeCli { .. } | CliWorkbenchTarget::ManagedCodex { .. }
    ) {
        Some(child_access::ChildAccess::start(&scope, &id).await.map_err(|_| unavailable())?)
    } else {
        None
    };
    let context = child_access.as_ref().map(|access| access.context().to_owned());
    let access_rebind = child_access.as_ref().map(child_access::ChildAccess::rebind_info);
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let managed = if let CliWorkbenchTarget::ManagedCodex { model } = &target {
        Some(managed_codex::prepare(&scope, &directory, &id, model, false).await?)
    } else {
        None
    };
    let (launch_scope, launch_target, cwd) = (scope.clone(), target.clone(), directory.clone());
    let spawn_id = id.clone();
    let spawn_surface = ssh_surface;
    let pty_host = authority.pty_host();
    let process = tokio::task::spawn_blocking(move || {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        let (command, owner) = match managed {
            Some(launch) => {
                let mut command = gateway_agent_apps::launch::workbench_managed_codex_command(
                    launch_scope.tenant_scope(),
                    &launch_target,
                    &cwd,
                    launch.executable,
                )
                .map_err(launch_error)?;
                command.env("CODEX_HOME", launch.profile.directory());
                command.env("SHIJU_CODEX_RELAY_TOKEN", launch.profile.binding.bearer_token());
                (command, Some(launch.profile))
            }
            None => (
                terminal_command(
                    &launch_scope,
                    &launch_target,
                    &cwd,
                    initial_prompt.as_deref(),
                    continue_latest,
                )?,
                None,
            ),
        };
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        let command = terminal_command(
            &launch_scope,
            &launch_target,
            &cwd,
            initial_prompt.as_deref(),
            continue_latest,
        )?;
        let mut command = command;
        set_child_context(&mut command, context);
        let size = PtySize { rows: 24, cols: 80 };
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        if let Some(owner) = owner {
            return WorkbenchPty::spawn_with_owner(
                command,
                &agent_paths::paths().state,
                size,
                owner,
            )
            .map(PtyProcess::InProcess)
            .map_err(|_| unavailable());
        }
        if let Some(host) = pty_host {
            let mut meta = HostedSessionMetadata {
                scope: launch_scope,
                directory: cwd,
                target: launch_target,
                ssh_surface: spawn_surface,
                #[cfg(target_os = "macos")]
                child_identity: None,
                child_access: access_rebind,
                #[cfg(target_os = "macos")]
                recovery: None,
            };
            let initial_meta = serde_json::to_value(&meta).map_err(|_| unavailable())?;
            let hosted =
                host.spawn(spawn_id, &command, size, initial_meta).map_err(|_| unavailable())?;
            #[cfg(target_os = "macos")]
            {
                meta.child_identity = process_identity(hosted.pid());
                if let Ok(updated) = serde_json::to_value(&meta) {
                    let _ = hosted.update_metadata(updated);
                }
            }
            return Ok(PtyProcess::Hosted(Arc::new(hosted)));
        }
        WorkbenchPty::spawn(command, &agent_paths::paths().state, size)
            .map(PtyProcess::InProcess)
            .map_err(|_| unavailable())
    })
    .await
    .map_err(|_| unavailable())??;
    let info = CliWorkbenchSession {
        id,
        project_id: scope.project_id().as_ref().to_owned(),
        directory,
        capabilities: capabilities(&target),
        agent_activity: None,
        acp_model_source: None,
        acp_model: None,
        acp_native_selection: None,
        reasoning_effort: None,
        ssh_surface,
        recent_request_ids: Vec::new(),
        target,
        state: ProcessState::Running,
    };
    let pty = Pty::new(
        process,
        authority.gateway_id(),
        #[cfg(target_os = "macos")]
        None,
        #[cfg(target_os = "macos")]
        None,
        #[cfg(target_os = "macos")]
        None,
    );
    match insert_session(
        Session { scope, info, acp: None, turn: None, terminal: Some(pty.clone()), child_access },
        Some(&authority),
    ) {
        Ok(created) => Ok(created),
        Err(err) => {
            cleanup_uninserted_pty(pty).await;
            Err(err)
        }
    }
}

async fn cleanup_uninserted_pty(pty: Arc<Pty>) {
    if pty.process.is_hosted() {
        let _ = tokio::task::spawn_blocking(move || pty.process.stop()).await;
    }
}

fn set_child_context(command: &mut std::process::Command, context: Option<String>) {
    if let Some(context) = context {
        command.env(vw_api_types::cli_workbench::CHILD_CONTEXT_ENV, context);
        let path =
            command.get_envs().find_map(|(key, value)| (key == "PATH").then_some(value).flatten());
        if let Some(path) = child_access::cli_search_path(path) {
            command.env("PATH", path);
        }
    }
}

#[cfg(target_os = "macos")]
pub(in super::super) async fn start_codex_recovery(
    scope: ProjectScope,
    store: Arc<super::super::recovery_store::RecoveryStore>,
    record: super::super::recovery_store::RecoveryRecord,
    current_host_id: &str,
    continue_latest: bool,
    authority: Authority,
) -> Result<(StatusCode, Json<CliWorkbenchSession>), WorkbenchError> {
    use super::super::recovery_store::{NativeSessionRef, RecoveryState, RecoveryTarget};

    let target = match &record.launch.target {
        RecoveryTarget::NativeCodex => CliWorkbenchTarget::NativeCli { app_id: "codex".into() },
        #[cfg(target_arch = "aarch64")]
        RecoveryTarget::ManagedCodex { model } if !continue_latest => {
            CliWorkbenchTarget::ManagedCodex { model: model.clone() }
        }
        _ => return Err(unavailable()),
    };
    authority.require_target(&target)?;
    let invalid_attempt = || {
        error(
            StatusCode::CONFLICT,
            ErrorCode::RequestConflict,
            "Codex recovery attempt is no longer current",
        )
    };
    let attempt =
        record.attempt.filter(|attempt| attempt.child.is_none()).ok_or_else(invalid_attempt)?;
    if record.launch.host_id != current_host_id || record.state != RecoveryState::Starting {
        return Err(invalid_attempt());
    }
    let id = record.session_id.clone();
    let directory = record.launch.directory.clone();
    let project = gateway_project::load_project(&scope).await.map_err(|_| not_found())?;
    let mut registered = false;
    for root in std::iter::once(&project.worktree).chain(&project.sandboxes) {
        if tokio::fs::canonicalize(root).await.is_ok_and(|path| path == FsPath::new(&directory)) {
            registered = true;
            break;
        }
    }
    if !registered {
        return Err(error(
            StatusCode::GONE,
            ErrorCode::NotFound,
            "workbench recovery directory is unavailable",
        ));
    }
    let expected = match &record.reference {
        Some(NativeSessionRef::Codex { id, .. }) => Some(*id),
        None if record.auto_resume => None,
        _ => return Err(invalid_attempt()),
    };
    #[cfg(target_arch = "aarch64")]
    let managed = if let CliWorkbenchTarget::ManagedCodex { model } = &target {
        Some(managed_codex::prepare(&scope, &directory, &id, model, true).await?)
    } else {
        None
    };
    let lookup_store = store.clone();
    let lookup_scope = scope.clone();
    #[cfg(target_arch = "aarch64")]
    let launch_target = target.clone();
    let (planned, owner) = tokio::task::spawn_blocking(move || {
        if lookup_store.get(&lookup_scope, &record.session_id).ok().as_ref() != Some(&record) {
            return Err(invalid_attempt());
        }
        let reference = match &record.reference {
            Some(NativeSessionRef::Codex { id, installation_id }) => {
                Some((*id, installation_id.as_str()))
            }
            _ => None,
        };
        #[cfg(target_arch = "aarch64")]
        if let Some(launch) = managed {
            let planned = managed_codex::recovery_command(
                &lookup_scope,
                &launch_target,
                &record.launch.directory,
                &launch,
                reference,
            )?;
            return Ok((planned, Some(launch.profile)));
        }
        let planned = if continue_latest && reference.is_none() {
            gateway_agent_apps::launch::workbench_codex_continue_recovery_command(
                &lookup_scope,
                FsPath::new(&record.launch.directory),
            )
            .map_err(codex_launch_error)?
        } else {
            gateway_agent_apps::launch::workbench_codex_recovery_command(
                &lookup_scope,
                FsPath::new(&record.launch.directory),
                reference,
            )
            .map_err(codex_launch_error)?
        };
        Ok((planned, None::<llm_runtime::acp::model_source::profile::AcpLaunchProfile>))
    })
    .await
    .map_err(|_| unavailable())??;
    let mut command = planned.command;
    let resume = match expected {
        Some(id) => Some((id, planned.verified_rollout.as_deref().ok_or_else(invalid_attempt)?)),
        None => None,
    };
    codex_resume::check_recovery(&command, resume, owner.is_some()).await.map_err(|cause| {
        match cause {
            codex_resume::PreflightError::ApprovalRequired => error(
                StatusCode::PRECONDITION_FAILED,
                ErrorCode::AwaitingApproval,
                "Codex requires approval for the workbench SessionStart hook",
            ),
            codex_resume::PreflightError::Unavailable => {
                codex_launch_error(StatusCode::NOT_IMPLEMENTED)
            }
            codex_resume::PreflightError::HistoryMismatch => {
                codex_launch_error(StatusCode::UNPROCESSABLE_ENTITY)
            }
        }
    })?;
    let child_access =
        child_access::ChildAccess::start(&scope, &id).await.map_err(|_| unavailable())?;
    set_child_context(&mut command, Some(child_access.context().to_owned()));
    let capture = codex_resume::Capture::bind(
        &mut command,
        codex_resume::Binding {
            scope: scope.clone(),
            session_id: id.clone(),
            generation: attempt.generation,
            store: store.clone(),
            directory: directory.clone().into(),
            history_root: planned.history_root,
            installation_id: planned.installation_id,
            expected,
            allow_resume_on_startup: continue_latest,
        },
    )
    .map_err(|_| codex_launch_error(StatusCode::NOT_IMPLEMENTED))?;
    let launch_scope = scope.clone();
    let launch_id = id.clone();
    let launch_store = store.clone();
    let launch_dir = directory.clone();
    let launch_target_meta = target.clone();
    let access_rebind = child_access.rebind_info();
    let (process, identity, authority) = tokio::task::spawn_blocking(move || {
        authority.require()?;
        let current = launch_store.get(&launch_scope, &launch_id).map_err(|_| invalid_attempt())?;
        if current.attempt != Some(attempt) || current.state != RecoveryState::Starting {
            return Err(invalid_attempt());
        }
        let size = PtySize { rows: 24, cols: 80 };
        let process = if owner.is_none()
            && let Some(host) = authority.pty_host()
        {
            let mut meta = HostedSessionMetadata {
                scope: launch_scope.clone(),
                directory: launch_dir,
                target: launch_target_meta,
                ssh_surface: None,
                child_identity: None,
                child_access: Some(access_rebind),
                recovery: Some(HostedRecoveryMetadata {
                    generation: attempt.generation,
                    app_id: None,
                    capture: None,
                }),
            };
            let initial_meta = serde_json::to_value(&meta).map_err(|_| unavailable())?;
            let hosted = host
                .spawn(launch_id.clone(), &command, size, initial_meta)
                .map_err(|_| unavailable())?;
            let Some(identity) = process_identity(hosted.pid()) else {
                let _ = hosted.stop();
                return Err(unavailable());
            };
            meta.child_identity = Some(identity);
            if serde_json::to_value(&meta)
                .ok()
                .and_then(|val| hosted.update_metadata(val).ok())
                .is_none()
            {
                let _ = hosted.stop();
                return Err(unavailable());
            }
            if launch_store
                .record_process(&launch_scope, &launch_id, attempt.generation, identity)
                .is_err()
            {
                let _ = hosted.stop();
                return Err(invalid_attempt());
            }
            return Ok((PtyProcess::Hosted(Arc::new(hosted)), identity, authority));
        } else {
            WorkbenchPty::spawn_with_owner(command, &agent_paths::paths().state, size, owner)
                .map(PtyProcess::InProcess)
                .map_err(|_| unavailable())?
        };
        let identity = process_identity(process.pid()).ok_or_else(unavailable)?;
        launch_store
            .record_process(&launch_scope, &launch_id, attempt.generation, identity)
            .map_err(|_| invalid_attempt())?;
        Ok((process, identity, authority))
    })
    .await
    .map_err(|_| unavailable())??;
    let tracked = recovery::TrackedAttempt::new(scope, id, store, attempt);
    let pty = Pty::new(
        process,
        authority.gateway_id(),
        Some(NativeCapture::Codex(capture)),
        None,
        Some(tracked.clone()),
    );
    let result = match recovery::publish(
        &tracked,
        directory,
        target,
        pty.clone(),
        Some(child_access),
        &authority,
    ) {
        Ok(published) => published,
        Err(err) => {
            cleanup_uninserted_pty(pty).await;
            return Err(err);
        }
    };
    if let Some(NativeCapture::Codex(capture)) = pty.native_capture.lock().as_ref() {
        capture.register(identity);
    }
    supervise(pty);
    Ok(result)
}

#[cfg(target_os = "macos")]
pub(in super::super) async fn start_agy_recovery(
    scope: ProjectScope,
    store: Arc<super::super::recovery_store::RecoveryStore>,
    record: super::super::recovery_store::RecoveryRecord,
    current_host_id: &str,
    continue_latest: bool,
    authority: Authority,
) -> Result<(StatusCode, Json<CliWorkbenchSession>), WorkbenchError> {
    use super::super::recovery_store::{NativeSessionRef, RecoveryState, RecoveryTarget};

    if record.launch.target != RecoveryTarget::NativeAgy {
        return Err(unavailable());
    }
    let target = CliWorkbenchTarget::NativeCli { app_id: "agy".into() };
    authority.require_target(&target)?;
    let invalid_attempt = || {
        error(
            StatusCode::CONFLICT,
            ErrorCode::RequestConflict,
            "Antigravity recovery attempt is no longer current",
        )
    };
    let attempt =
        record.attempt.filter(|attempt| attempt.child.is_none()).ok_or_else(invalid_attempt)?;
    if record.launch.host_id != current_host_id || record.state != RecoveryState::Starting {
        return Err(invalid_attempt());
    }
    let id = record.session_id.clone();
    let directory = record.launch.directory.clone();
    let project = gateway_project::load_project(&scope).await.map_err(|_| not_found())?;
    let mut registered = false;
    for root in std::iter::once(&project.worktree).chain(&project.sandboxes) {
        if tokio::fs::canonicalize(root).await.is_ok_and(|path| path == FsPath::new(&directory)) {
            registered = true;
            break;
        }
    }
    if !registered {
        return Err(error(
            StatusCode::GONE,
            ErrorCode::NotFound,
            "workbench recovery directory is unavailable",
        ));
    }
    let expected = match &record.reference {
        Some(NativeSessionRef::Agy { id, .. }) if !continue_latest => Some(*id),
        None if record.auto_resume => None,
        _ => return Err(invalid_attempt()),
    };
    let lookup_store = store.clone();
    let lookup_scope = scope.clone();
    let planned = tokio::task::spawn_blocking(move || {
        if lookup_store.get(&lookup_scope, &record.session_id).ok().as_ref() != Some(&record) {
            return Err(invalid_attempt());
        }
        let reference = match &record.reference {
            Some(NativeSessionRef::Agy { id, installation_id }) => {
                Some((*id, installation_id.as_str()))
            }
            _ => None,
        };
        gateway_agent_apps::launch::workbench_agy_recovery_command(
            &lookup_scope,
            FsPath::new(&record.launch.directory),
            reference,
            continue_latest,
        )
        .map_err(agy_launch_error)
    })
    .await
    .map_err(|_| unavailable())??;
    let mut command = planned.command;
    let child_access =
        child_access::ChildAccess::start(&scope, &id).await.map_err(|_| unavailable())?;
    set_child_context(&mut command, Some(child_access.context().to_owned()));
    let launch_scope = scope.clone();
    let launch_id = id.clone();
    let launch_store = store.clone();
    let launch_dir = directory.clone();
    let launch_target_meta = target.clone();
    let access_rebind = child_access.rebind_info();
    let meta_history_root = planned.history_root.clone();
    let meta_installation_id = planned.installation_id.clone();
    let unreferenced_start = expected.is_none();
    let (process, identity, authority) = tokio::task::spawn_blocking(move || {
        authority.require()?;
        let current = launch_store.get(&launch_scope, &launch_id).map_err(|_| invalid_attempt())?;
        if current.attempt != Some(attempt) || current.state != RecoveryState::Starting {
            return Err(invalid_attempt());
        }
        let size = PtySize { rows: 24, cols: 80 };
        let process = if let Some(host) = authority.pty_host() {
            let mut meta = HostedSessionMetadata {
                scope: launch_scope.clone(),
                directory: launch_dir,
                target: launch_target_meta,
                ssh_surface: None,
                child_identity: None,
                child_access: Some(access_rebind),
                recovery: Some(HostedRecoveryMetadata {
                    generation: attempt.generation,
                    app_id: Some("agy".into()),
                    capture: Some(HostedRuntimeCapture::Agy {
                        history_root: meta_history_root,
                        installation_id: meta_installation_id,
                    }),
                }),
            };
            let initial_meta = serde_json::to_value(&meta).map_err(|_| unavailable())?;
            let hosted = host
                .spawn(launch_id.clone(), &command, size, initial_meta)
                .map_err(|_| unavailable())?;
            let Some(identity) = process_identity(hosted.pid()) else {
                let _ = hosted.stop();
                return Err(unavailable());
            };
            meta.child_identity = Some(identity);
            if serde_json::to_value(&meta)
                .ok()
                .and_then(|val| hosted.update_metadata(val).ok())
                .is_none()
            {
                let _ = hosted.stop();
                return Err(unavailable());
            }
            PtyProcess::Hosted(Arc::new(hosted))
        } else {
            WorkbenchPty::spawn(command, &agent_paths::paths().state, size)
                .map(PtyProcess::InProcess)
                .map_err(|_| unavailable())?
        };
        let Some(identity) = process_identity(process.pid()) else {
            let _ = process.stop();
            return Err(unavailable());
        };
        if launch_store
            .record_process(&launch_scope, &launch_id, attempt.generation, identity)
            .is_err()
        {
            let _ = process.stop();
            return Err(invalid_attempt());
        }
        if unreferenced_start
            && launch_store
                .confirm_agy_unreferenced_start(
                    &launch_scope,
                    &launch_id,
                    attempt.generation,
                    identity,
                )
                .is_err()
        {
            let _ = process.stop();
            return Err(invalid_attempt());
        }
        Ok((process, identity, authority))
    })
    .await
    .map_err(|_| unavailable())??;
    let capture = agy_resume::Capture::new(agy_resume::Binding {
        scope: scope.clone(),
        session_id: id.clone(),
        generation: attempt.generation,
        store: store.clone(),
        directory: directory.clone().into(),
        history_root: planned.history_root,
        installation_id: planned.installation_id,
        expected,
        child: identity,
    });
    let tracked = recovery::TrackedAttempt::new(scope, id, store, attempt);
    let pty = Pty::new(
        process,
        authority.gateway_id(),
        Some(NativeCapture::Agy(capture)),
        Some("agy".into()),
        Some(tracked.clone()),
    );
    let result = match recovery::publish(
        &tracked,
        directory,
        target,
        pty.clone(),
        Some(child_access),
        &authority,
    ) {
        Ok(published) => published,
        Err(err) => {
            cleanup_uninserted_pty(pty).await;
            return Err(err);
        }
    };
    supervise(pty);
    Ok(result)
}

#[cfg(target_os = "macos")]
pub(in super::super) async fn start_extra_native_recovery(
    scope: ProjectScope,
    store: Arc<super::super::recovery_store::RecoveryStore>,
    record: super::super::recovery_store::RecoveryRecord,
    current_host_id: &str,
    continue_latest: bool,
    authority: Authority,
) -> Result<(StatusCode, Json<CliWorkbenchSession>), WorkbenchError> {
    use super::super::recovery_store::{NativeSessionRef, RecoveryState, RecoveryTarget};

    let RecoveryTarget::NativeCli { app_id } = &record.launch.target else {
        return Err(unavailable());
    };
    let app_id = app_id.clone();
    if !gateway_agent_apps::launch::RECOVERABLE_EXTRA_NATIVE_CLIS.contains(&app_id.as_str()) {
        return Err(unavailable());
    }
    let target = CliWorkbenchTarget::NativeCli { app_id: app_id.clone() };
    authority.require_target(&target)?;
    let invalid_attempt = || {
        error(
            StatusCode::CONFLICT,
            ErrorCode::RequestConflict,
            "native CLI recovery attempt is no longer current",
        )
    };
    let attempt =
        record.attempt.filter(|attempt| attempt.child.is_none()).ok_or_else(invalid_attempt)?;
    if record.launch.host_id != current_host_id || record.state != RecoveryState::Starting {
        return Err(invalid_attempt());
    }
    let id = record.session_id.clone();
    let directory = record.launch.directory.clone();
    let project = gateway_project::load_project(&scope).await.map_err(|_| not_found())?;
    let mut registered = false;
    for root in std::iter::once(&project.worktree).chain(&project.sandboxes) {
        if tokio::fs::canonicalize(root).await.is_ok_and(|path| path == FsPath::new(&directory)) {
            registered = true;
            break;
        }
    }
    if !registered {
        return Err(error(
            StatusCode::GONE,
            ErrorCode::NotFound,
            "workbench recovery directory is unavailable",
        ));
    }
    let expected = match &record.reference {
        Some(NativeSessionRef::NativeCli { app_id: ref_app, id, .. })
            if ref_app == &app_id && !continue_latest =>
        {
            Some(id.clone())
        }
        None if record.auto_resume => None,
        _ => return Err(invalid_attempt()),
    };
    let lookup_store = store.clone();
    let lookup_scope = scope.clone();
    let lookup_app = app_id.clone();
    let planned = tokio::task::spawn_blocking(move || {
        if lookup_store.get(&lookup_scope, &record.session_id).ok().as_ref() != Some(&record) {
            return Err(invalid_attempt());
        }
        let occupied = if continue_latest && record.reference.is_none() {
            lookup_store
                .occupied_references(&record.launch.host_id, &format!("native:{lookup_app}"))
                .unwrap_or_default()
        } else {
            Default::default()
        };
        let reference = match &record.reference {
            Some(NativeSessionRef::NativeCli { id, installation_id, .. }) => {
                Some((id.as_str(), installation_id.as_str()))
            }
            _ => None,
        };
        gateway_agent_apps::launch::workbench_extra_native_recovery_command(
            &lookup_scope,
            &lookup_app,
            FsPath::new(&record.launch.directory),
            reference,
            continue_latest,
            &occupied,
        )
        .map_err(extra_native_launch_error)
    })
    .await
    .map_err(|_| unavailable())??;
    let mut command = planned.command;
    let child_access =
        child_access::ChildAccess::start(&scope, &id).await.map_err(|_| unavailable())?;
    set_child_context(&mut command, Some(child_access.context().to_owned()));
    let launch_scope = scope.clone();
    let launch_id = id.clone();
    let launch_store = store.clone();
    let launch_dir = directory.clone();
    let launch_target_meta = target.clone();
    let access_rebind = child_access.rebind_info();
    let spawn_app = app_id.clone();
    let bound_session_id = planned.bound_session_id.clone();
    let installation_id = planned.installation_id.clone();
    let meta_history_root = planned.history_root.clone();
    let unreferenced_start = expected.is_none() && bound_session_id.is_none();
    let (process, identity, authority) = tokio::task::spawn_blocking(move || {
        authority.require()?;
        let current = launch_store.get(&launch_scope, &launch_id).map_err(|_| invalid_attempt())?;
        if current.attempt != Some(attempt) || current.state != RecoveryState::Starting {
            return Err(invalid_attempt());
        }
        let size = PtySize { rows: 24, cols: 80 };
        let process = if let Some(host) = authority.pty_host() {
            let runtime_capture = (spawn_app == "kimi").then(|| HostedRuntimeCapture::Kimi {
                history_root: meta_history_root,
                installation_id: installation_id.clone(),
            });
            let mut meta = HostedSessionMetadata {
                scope: launch_scope.clone(),
                directory: launch_dir,
                target: launch_target_meta,
                ssh_surface: None,
                child_identity: None,
                child_access: Some(access_rebind),
                recovery: Some(HostedRecoveryMetadata {
                    generation: attempt.generation,
                    app_id: Some(spawn_app.clone()),
                    capture: runtime_capture,
                }),
            };
            let initial_meta = serde_json::to_value(&meta).map_err(|_| unavailable())?;
            let hosted = host
                .spawn(launch_id.clone(), &command, size, initial_meta)
                .map_err(|_| unavailable())?;
            let Some(identity) = process_identity(hosted.pid()) else {
                let _ = hosted.stop();
                return Err(unavailable());
            };
            meta.child_identity = Some(identity);
            if serde_json::to_value(&meta)
                .ok()
                .and_then(|val| hosted.update_metadata(val).ok())
                .is_none()
            {
                let _ = hosted.stop();
                return Err(unavailable());
            }
            PtyProcess::Hosted(Arc::new(hosted))
        } else {
            WorkbenchPty::spawn(command, &agent_paths::paths().state, size)
                .map(PtyProcess::InProcess)
                .map_err(|_| unavailable())?
        };
        let identity = match process_identity(process.pid()) {
            Some(identity) => identity,
            None => {
                let _ = process.stop();
                return Err(unavailable());
            }
        };
        if launch_store
            .record_process(&launch_scope, &launch_id, attempt.generation, identity)
            .is_err()
        {
            let _ = process.stop();
            return Err(invalid_attempt());
        }
        if let Some(bound_id) = bound_session_id {
            let reference =
                NativeSessionRef::NativeCli { app_id: spawn_app, id: bound_id, installation_id };
            if launch_store
                .confirm_native_start(
                    &launch_scope,
                    &launch_id,
                    attempt.generation,
                    identity,
                    reference,
                )
                .is_err()
            {
                let _ = process.stop();
                return Err(invalid_attempt());
            }
        } else if unreferenced_start
            && launch_store
                .confirm_unreferenced_native_start(
                    &launch_scope,
                    &launch_id,
                    attempt.generation,
                    identity,
                )
                .is_err()
        {
            let _ = process.stop();
            return Err(invalid_attempt());
        }
        Ok((process, identity, authority))
    })
    .await
    .map_err(|_| unavailable())??;
    let capture = (app_id == "kimi").then(|| {
        NativeCapture::Kimi(kimi_resume::Capture::new(kimi_resume::Binding {
            scope: scope.clone(),
            session_id: id.clone(),
            generation: attempt.generation,
            store: store.clone(),
            directory: directory.clone().into(),
            history_root: planned.history_root,
            installation_id: planned.installation_id,
            expected,
            child: identity,
        }))
    });
    let tracked = recovery::TrackedAttempt::new(scope, id, store, attempt);
    let pty =
        Pty::new(process, authority.gateway_id(), capture, Some(app_id), Some(tracked.clone()));
    let result = match recovery::publish(
        &tracked,
        directory,
        target,
        pty.clone(),
        Some(child_access),
        &authority,
    ) {
        Ok(published) => published,
        Err(err) => {
            cleanup_uninserted_pty(pty).await;
            return Err(err);
        }
    };
    supervise(pty);
    Ok(result)
}

#[cfg(target_os = "macos")]
fn supervise(pty: Arc<Pty>) {
    tokio::spawn(async move {
        let mut previous_activity = None;
        loop {
            if pty.detached.load(Ordering::SeqCst) {
                break;
            }
            #[cfg(test)]
            pty.supervision_cycle.notify_one();
            tokio::time::sleep(Duration::from_millis(500)).await;
            if pty.detached.load(Ordering::SeqCst) {
                break;
            }
            let poll = if pty.is_hosted() {
                let query = pty.clone();
                match tokio::task::spawn_blocking(move || query.supervision_poll()).await {
                    Ok(res) => res,
                    Err(_) => break,
                }
            } else {
                pty.supervision_poll()
            };
            let (exit, observed) = match poll {
                Ok(pair) => pair,
                Err(err) if pty.is_hosted() && err.kind() != io::ErrorKind::NotFound => continue,
                Err(_) => break,
            };
            let activity = observed.filter(|activity| Some(*activity) != previous_activity);
            if exit.is_none() && activity.is_none() && !pty.needs_capture_poll {
                continue;
            }
            let watch = pty.clone();
            let result = tokio::task::spawn_blocking(move || {
                if watch.detached.load(Ordering::SeqCst) {
                    return (true, false);
                }
                if exit.is_none()
                    && let Some(capture) = watch.native_capture.lock().as_mut()
                {
                    capture.poll_runtime();
                }
                let tracked = watch.recovery.as_ref().expect("supervised PTY is enrolled");
                let recorded = activity.is_some_and(|activity| tracked.observe(activity));
                let finished = exit.is_some() && tracked.finish(false, watch.codex_confirmation());
                if finished {
                    watch.native_capture.lock().take();
                }
                (finished, recorded)
            })
            .await;
            match result {
                Ok((false, true)) => previous_activity = activity,
                Ok((false, false)) => {}
                _ => break,
            }
        }
    });
}

#[cfg(target_os = "macos")]
pub(in super::super) fn stop_recovery_pty(pty: &Pty, shutdown: bool) {
    if let Some(tracked) = &pty.recovery {
        if let Some(capture) = pty.native_capture.lock().as_mut() {
            capture.poll_runtime();
        }
        if shutdown && let Some(activity) = pty.recovery_activity() {
            tracked.observe(activity);
        }
        let confirmation = pty.codex_confirmation();
        pty.native_capture.lock().take();
        if pty.process.stop().is_ok() {
            tracked.finish(shutdown, confirmation);
        }
    }
}

#[cfg(all(test, unix))]
pub(in super::super) fn fixture_pty(process: WorkbenchPty) -> Arc<Pty> {
    Pty::new(
        PtyProcess::InProcess(process),
        None,
        #[cfg(target_os = "macos")]
        None,
        #[cfg(target_os = "macos")]
        None,
        #[cfg(target_os = "macos")]
        None,
    )
}

#[cfg(all(test, target_os = "macos"))]
pub(in super::super) fn recovery_fixture_pty(
    process: WorkbenchPty,
    tracked: recovery::TrackedAttempt,
) -> Arc<Pty> {
    let pty = Pty::new(PtyProcess::InProcess(process), None, None, None, Some(tracked));
    supervise(pty.clone());
    pty
}

#[cfg(all(test, target_os = "macos"))]
impl Pty {
    pub(in super::super) fn pid(&self) -> u32 {
        self.process.pid()
    }
}

#[cfg(target_os = "macos")]
fn codex_launch_error(status: StatusCode) -> WorkbenchError {
    match status {
        StatusCode::NOT_FOUND => {
            error(status, ErrorCode::NotFound, "Codex session history is missing")
        }
        StatusCode::NOT_IMPLEMENTED => {
            error(status, ErrorCode::Unavailable, "Codex SessionStart recovery is unavailable")
        }
        StatusCode::PRECONDITION_FAILED => error(
            status,
            ErrorCode::Unavailable,
            "Codex history directory is unavailable for recovery",
        ),
        StatusCode::FAILED_DEPENDENCY => {
            error(status, ErrorCode::Unavailable, "the selected Codex installation is unavailable")
        }
        StatusCode::UNPROCESSABLE_ENTITY => error(
            status,
            ErrorCode::InvalidRequest,
            "Codex recovery directory or history does not match",
        ),
        _ => launch_error(status),
    }
}

#[cfg(target_os = "macos")]
fn agy_launch_error(status: StatusCode) -> WorkbenchError {
    match status {
        StatusCode::NOT_FOUND => {
            error(status, ErrorCode::NotFound, "Antigravity session history is missing")
        }
        StatusCode::PRECONDITION_FAILED => error(
            status,
            ErrorCode::Unavailable,
            "Antigravity history directory is unavailable for recovery",
        ),
        StatusCode::FAILED_DEPENDENCY => error(
            status,
            ErrorCode::Unavailable,
            "the selected Antigravity installation is unavailable",
        ),
        StatusCode::UNPROCESSABLE_ENTITY => error(
            status,
            ErrorCode::InvalidRequest,
            "Antigravity recovery directory or history does not match",
        ),
        _ => launch_error(status),
    }
}

#[cfg(target_os = "macos")]
fn extra_native_launch_error(status: StatusCode) -> WorkbenchError {
    match status {
        StatusCode::NOT_FOUND => {
            error(status, ErrorCode::NotFound, "native CLI session history is missing")
        }
        StatusCode::PRECONDITION_FAILED => error(
            status,
            ErrorCode::Unavailable,
            "native CLI history directory is unavailable for recovery",
        ),
        StatusCode::FAILED_DEPENDENCY => error(
            status,
            ErrorCode::Unavailable,
            "the selected native CLI installation is unavailable",
        ),
        StatusCode::UNPROCESSABLE_ENTITY => error(
            status,
            ErrorCode::InvalidRequest,
            "native CLI recovery directory or history does not match",
        ),
        _ => launch_error(status),
    }
}

fn terminal_command(
    scope: &ProjectScope,
    target: &CliWorkbenchTarget,
    cwd: &str,
    #[cfg_attr(not(target_os = "macos"), allow(unused_variables))] initial_prompt: Option<&str>,
    #[cfg_attr(not(target_os = "macos"), allow(unused_variables))] continue_latest: bool,
) -> Result<std::process::Command, WorkbenchError> {
    match target {
        CliWorkbenchTarget::Ssh { connection_id } if !continue_latest => {
            ssh::command(scope.tenant_scope(), connection_id, cwd)
        }
        CliWorkbenchTarget::Ssh { .. } => Err(unavailable()),
        #[cfg(target_os = "macos")]
        _ if continue_latest => gateway_agent_apps::launch::workbench_continue_command(
            scope.tenant_scope(),
            target,
            cwd,
        )
        .map_err(launch_error),
        #[cfg(target_os = "macos")]
        _ => gateway_agent_apps::launch::workbench_command(
            scope.tenant_scope(),
            target,
            cwd,
            initial_prompt,
        )
        .map_err(launch_error),
        #[cfg(not(target_os = "macos"))]
        _ => Err(unavailable()),
    }
}

#[cfg(target_os = "macos")]
fn launch_error(status: StatusCode) -> WorkbenchError {
    match status {
        StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED => {
            error(status, ErrorCode::Unauthorized, "native launch is not authorized")
        }
        StatusCode::UNPROCESSABLE_ENTITY => error(
            status,
            ErrorCode::InvalidRequest,
            "native launch directory or installation is invalid",
        ),
        _ => unavailable(),
    }
}

pub(in super::super) fn stop(session: &mut Session) -> CliWorkbenchSession {
    session.refresh_process_state();
    if session.info.state == ProcessState::Running
        && let Some(pty) = session.terminal.clone()
    {
        session.info.state = ProcessState::Stopping;
        session.revoke_child_access();
        tokio::task::spawn_blocking(move || {
            #[cfg(target_os = "macos")]
            if pty.recovery.is_some() {
                stop_recovery_pty(&pty, false);
                return;
            }
            let _ = pty.process.stop();
        });
    }
    session.info.clone()
}

pub(super) async fn adopt_hosted_sessions(gateway: &LocalWorkbenchGateway) {
    let Some(pty_host) = gateway.pty_host() else {
        return;
    };
    let list_client = pty_host.clone();
    let Ok(Ok(summaries)) =
        tokio::task::spawn_blocking(move || list_client.list_if_running()).await
    else {
        return;
    };
    if summaries.is_empty() {
        return;
    }

    #[cfg(target_os = "macos")]
    let supervisor = gateway.recovery_supervisor().clone();
    #[cfg(target_os = "macos")]
    let _gate = supervisor.gate.lock().await;
    #[cfg(target_os = "macos")]
    let host_identity = supervisor.identity().ok().map(|id| (id.host.clone(), id.owner));
    #[cfg(target_os = "macos")]
    let store = supervisor.journal().await.ok();

    for summary in summaries {
        let Ok(meta) = serde_json::from_value::<HostedSessionMetadata>(summary.metadata) else {
            remove_hosted_session(&pty_host, &summary.id).await;
            continue;
        };
        if summary.exit_raw.is_some() {
            #[cfg(target_os = "macos")]
            if let (Some(rec_meta), Some(store), Some((_, owner)), Some(child_id)) =
                (&meta.recovery, &store, host_identity.as_ref(), meta.child_identity)
            {
                let finish_store = store.clone();
                let finish_scope = meta.scope.clone();
                let finish_id = summary.id.clone();
                let generation = rec_meta.generation;
                let owner = *owner;
                let _ = tokio::task::spawn_blocking(move || {
                    if let Ok(adopted) = finish_store.adopt_attempt(
                        &finish_scope,
                        &finish_id,
                        generation,
                        owner,
                        child_id,
                    ) && let Some(attempt) = adopted.attempt
                    {
                        let tracked = recovery::TrackedAttempt::new(
                            finish_scope,
                            finish_id,
                            finish_store,
                            attempt,
                        );
                        tracked.finish(false, None);
                    }
                })
                .await;
            }
            remove_hosted_session(&pty_host, &summary.id).await;
            continue;
        }

        #[cfg(target_os = "macos")]
        let Some(actual_identity) = process_identity(summary.pid) else {
            remove_hosted_session(&pty_host, &summary.id).await;
            continue;
        };
        #[cfg(target_os = "macos")]
        if meta.child_identity.is_some_and(|expected| expected != actual_identity) {
            remove_hosted_session(&pty_host, &summary.id).await;
            continue;
        }

        #[cfg(target_os = "macos")]
        if let Some(rec_meta) = meta.recovery {
            use super::super::recovery_store::{NativeSessionRef, RecoveryState, RecoveryTarget};

            let (Some(store), Some((_, owner))) = (&store, host_identity.as_ref()) else {
                remove_hosted_session(&pty_host, &summary.id).await;
                continue;
            };
            let adopt_store = store.clone();
            let adopt_scope = meta.scope.clone();
            let adopt_id = summary.id.clone();
            let generation = rec_meta.generation;
            let owner = *owner;
            let adopted = tokio::task::spawn_blocking(move || {
                let current = adopt_store.get(&adopt_scope, &adopt_id).ok()?;
                if current.state == RecoveryState::Stopped {
                    return None;
                }
                if matches!(current.launch.target, RecoveryTarget::NativeCodex)
                    && current.state == RecoveryState::Starting
                {
                    let adopted = adopt_store
                        .adopt_attempt(&adopt_scope, &adopt_id, generation, owner, actual_identity)
                        .ok()?;
                    return Some((adopted, true));
                }
                let adopted = adopt_store
                    .adopt_attempt(&adopt_scope, &adopt_id, generation, owner, actual_identity)
                    .ok()?;
                Some((adopted, false))
            })
            .await
            .ok()
            .flatten();

            let Some((adopted, abort_unconfirmed_codex)) = adopted else {
                remove_hosted_session(&pty_host, &summary.id).await;
                continue;
            };
            let Some(attempt) = adopted.attempt else {
                remove_hosted_session(&pty_host, &summary.id).await;
                continue;
            };
            if abort_unconfirmed_codex {
                remove_hosted_session(&pty_host, &summary.id).await;
                let finish_store = store.clone();
                let finish_scope = meta.scope.clone();
                let finish_id = summary.id.clone();
                let confirmation =
                    adopted.reference.is_none().then_some(CodexConfirmation::Unavailable);
                let _ = tokio::task::spawn_blocking(move || {
                    let tracked = recovery::TrackedAttempt::new(
                        finish_scope,
                        finish_id,
                        finish_store,
                        attempt,
                    );
                    tracked.finish(true, confirmation);
                })
                .await;
                continue;
            }

            let native_capture = match rec_meta.capture {
                Some(HostedRuntimeCapture::Agy { history_root, installation_id }) => {
                    let expected = if adopted.state == RecoveryState::Starting {
                        match &adopted.reference {
                            Some(NativeSessionRef::Agy { id, .. }) => Some(*id),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    Some(NativeCapture::Agy(agy_resume::Capture::new(agy_resume::Binding {
                        scope: meta.scope.clone(),
                        session_id: summary.id.clone(),
                        generation: attempt.generation,
                        store: store.clone(),
                        directory: meta.directory.clone().into(),
                        history_root,
                        installation_id,
                        expected,
                        child: actual_identity,
                    })))
                }
                Some(HostedRuntimeCapture::Kimi { history_root, installation_id }) => {
                    let expected = if adopted.state == RecoveryState::Starting {
                        match &adopted.reference {
                            Some(NativeSessionRef::NativeCli { id, .. }) => Some(id.clone()),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    Some(NativeCapture::Kimi(kimi_resume::Capture::new(kimi_resume::Binding {
                        scope: meta.scope.clone(),
                        session_id: summary.id.clone(),
                        generation: attempt.generation,
                        store: store.clone(),
                        directory: meta.directory.clone().into(),
                        history_root,
                        installation_id,
                        expected,
                        child: actual_identity,
                    })))
                }
                None => None,
            };

            let child_access = match meta.child_access {
                Some(rebind) => {
                    child_access::ChildAccess::rebind(&meta.scope, &summary.id, rebind).await
                }
                None => None,
            };
            let hosted = pty_host.attach_existing(summary.id.clone(), summary.pid, None);
            let tracked = recovery::TrackedAttempt::new(
                meta.scope.clone(),
                summary.id.clone(),
                store.clone(),
                attempt,
            );
            let pty = Pty::new(
                PtyProcess::Hosted(Arc::new(hosted)),
                Some(gateway.gateway_id()),
                native_capture,
                rec_meta.app_id,
                Some(tracked),
            );
            let info = CliWorkbenchSession {
                id: summary.id.clone(),
                project_id: meta.scope.project_id().as_ref().to_owned(),
                directory: meta.directory,
                capabilities: capabilities(&meta.target),
                agent_activity: None,
                acp_model_source: None,
                acp_model: None,
                acp_native_selection: None,
                reasoning_effort: None,
                ssh_surface: meta.ssh_surface,
                recent_request_ids: Vec::new(),
                target: meta.target,
                state: ProcessState::Running,
            };
            let inserted = {
                let mut workbench = WORKBENCH.lock();
                if workbench.sessions.values().filter(|other| other.scope == meta.scope).count()
                    < MAX_SESSIONS_PER_PROJECT
                {
                    workbench.sessions.insert(
                        summary.id.clone(),
                        Session {
                            scope: meta.scope,
                            info,
                            acp: None,
                            turn: None,
                            terminal: Some(pty.clone()),
                            child_access,
                        },
                    );
                    true
                } else {
                    false
                }
            };
            if inserted {
                supervise(pty);
            }
            continue;
        }

        let child_access = match meta.child_access {
            Some(rebind) => {
                child_access::ChildAccess::rebind(&meta.scope, &summary.id, rebind).await
            }
            None => None,
        };
        let hosted = pty_host.attach_existing(summary.id.clone(), summary.pid, None);
        let pty = Pty::new(
            PtyProcess::Hosted(Arc::new(hosted)),
            Some(gateway.gateway_id()),
            #[cfg(target_os = "macos")]
            None,
            #[cfg(target_os = "macos")]
            None,
            #[cfg(target_os = "macos")]
            None,
        );
        let info = CliWorkbenchSession {
            id: summary.id.clone(),
            project_id: meta.scope.project_id().as_ref().to_owned(),
            directory: meta.directory,
            capabilities: capabilities(&meta.target),
            agent_activity: None,
            acp_model_source: None,
            acp_model: None,
            acp_native_selection: None,
            reasoning_effort: None,
            ssh_surface: meta.ssh_surface,
            recent_request_ids: Vec::new(),
            target: meta.target,
            state: ProcessState::Running,
        };
        let mut workbench = WORKBENCH.lock();
        if workbench.sessions.values().filter(|other| other.scope == meta.scope).count()
            < MAX_SESSIONS_PER_PROJECT
        {
            workbench.sessions.insert(
                summary.id,
                Session {
                    scope: meta.scope,
                    info,
                    acp: None,
                    turn: None,
                    terminal: Some(pty),
                    child_access,
                },
            );
        }
    }
}

async fn remove_hosted_session(pty_host: &PtyHostClient, session_id: &str) {
    let client = pty_host.clone();
    let id = session_id.to_owned();
    let _ = tokio::task::spawn_blocking(move || client.remove(&id)).await;
}

pub(super) async fn shutdown(gateway_id: Option<uuid::Uuid>) {
    let terminals = {
        let mut workbench = WORKBENCH.lock();
        let mut terminals = Vec::new();
        let mut removed = std::collections::HashSet::new();
        workbench.sessions.retain(|id, session| {
            let matches_gateway = session.terminal.as_ref().is_some_and(|pty| {
                gateway_id.is_none() || pty.gateway_id.is_none() || pty.gateway_id == gateway_id
            });
            if matches_gateway && let Some(pty) = session.terminal.clone() {
                pty.detached.store(true, Ordering::SeqCst);
                terminals.push(pty);
                removed.insert(id.clone());
                false
            } else {
                true
            }
        });
        workbench.deliveries.retain(|_, delivery| {
            !removed.contains(&delivery.updates.borrow().id.target_session_id)
        });
        terminals
    };
    if !terminals.is_empty() {
        let _ = tokio::task::spawn_blocking(move || {
            for pty in terminals {
                if pty.process.is_hosted() {
                    let exited = pty.exit_status().ok().flatten().is_some();
                    #[cfg(target_os = "macos")]
                    if let Some(tracked) = &pty.recovery {
                        if let Some(capture) = pty.native_capture.lock().as_mut() {
                            capture.poll_runtime();
                        }
                        if exited {
                            let confirmation = pty.codex_confirmation();
                            pty.native_capture.lock().take();
                            tracked.finish(false, confirmation);
                            pty.process.remove_hosted();
                        } else {
                            if let Some(activity) = pty.recovery_activity() {
                                tracked.observe(activity);
                            }
                            pty.native_capture.lock().take();
                        }
                        continue;
                    }
                    if exited {
                        pty.process.remove_hosted();
                    }
                    continue;
                }
                #[cfg(target_os = "macos")]
                if pty.recovery.is_some() {
                    stop_recovery_pty(&pty, true);
                    continue;
                }
                let _ = pty.process.stop();
            }
        })
        .await;
    }
}

fn terminal(
    tenant: TenantScope,
    project: String,
    session: &str,
    authority: &Authority,
) -> Result<Arc<Pty>, WorkbenchError> {
    let scope = project_scope(tenant, project)?;
    authority.require_local_pty()?;
    let mut workbench = WORKBENCH.lock();
    let session = workbench.session_mut(&scope, session)?;
    authority.require_target(&session.info.target)?;
    session.terminal.clone().ok_or_else(not_found)
}

#[derive(Deserialize)]
pub(super) struct OutputQuery {
    #[serde(default)]
    cursor: u64,
    #[serde(default)]
    wait_ms: u64,
}

pub(super) async fn output(
    Extension(tenant): Extension<TenantScope>,
    Path((project, session)): Path<(String, String)>,
    authority: Authority,
    Query(query): Query<OutputQuery>,
) -> Result<Json<CliWorkbenchTerminalOutput>, WorkbenchError> {
    let pty = terminal(tenant, project, &session, &authority)?;
    let wait = Duration::from_millis(query.wait_ms.min(MAX_OUTPUT_WAIT_MS));
    let output: PtyOutput = match &pty.process {
        PtyProcess::InProcess(local) => {
            let mut updates = pty.updates.subscribe();
            let mut attachment = local.attach(query.cursor).map_err(io_error)?;
            let mut output = local.read(&mut attachment, Duration::ZERO).map_err(io_error)?;
            if !wait.is_zero() && output.bytes.is_empty() && !output.truncated && !output.finished {
                let _ = tokio::time::timeout(wait, updates.changed()).await;
                authority.require_local_pty()?;
                output = local.read(&mut attachment, Duration::ZERO).map_err(io_error)?;
            }
            output
        }
        PtyProcess::Hosted(hosted) => {
            const HOSTED_READ_SLICE: Duration = Duration::from_millis(250);
            let deadline = tokio::time::Instant::now() + wait;
            let cursor = query.cursor;
            loop {
                authority.require_local_pty()?;
                let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                let slice =
                    if wait.is_zero() { Duration::ZERO } else { remaining.min(HOSTED_READ_SLICE) };
                let hosted = Arc::clone(hosted);
                let read_task = tokio::task::spawn_blocking(move || hosted.read(cursor, slice));
                let result = match authority.cancelled() {
                    Some(cancel) => tokio::select! {
                        biased;
                        () = cancel.cancelled() => return Err(unavailable()),
                        res = read_task => res,
                    },
                    None => read_task.await,
                };
                authority.require_local_pty()?;
                let output = result.map_err(|_| unavailable())?.map_err(io_error)?;
                if !output.bytes.is_empty()
                    || output.truncated
                    || output.finished
                    || tokio::time::Instant::now() >= deadline
                {
                    break output;
                }
            }
        }
    };
    Ok(Json(CliWorkbenchTerminalOutput {
        bytes: output.bytes,
        start: output.start,
        next: output.next,
        truncated: output.truncated,
        finished: output.finished,
    }))
}

pub(super) async fn input(
    Extension(tenant): Extension<TenantScope>,
    Path((project, session)): Path<(String, String)>,
    authority: Authority,
    Json(input): Json<CliWorkbenchTerminalInput>,
) -> Result<Json<()>, WorkbenchError> {
    let pty = terminal(tenant, project, &session, &authority)?;
    if input.bytes.len() > CLI_WORKBENCH_MAX_TERMINAL_INPUT
        || input.size.is_some_and(|size| size.rows == 0 || size.cols < 2)
    {
        return Err(error(
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidRequest,
            "invalid terminal input",
        ));
    }
    let _guard = pty.input.lock().await;
    match &pty.process {
        PtyProcess::InProcess(local) => {
            let attachment = local.attach(0).map_err(io_error)?;
            if let Some(size) = input.size {
                local
                    .resize(&attachment, PtySize { rows: size.rows, cols: size.cols })
                    .map_err(io_error)?;
            }
            let bytes = async {
                let mut remaining = input.bytes.as_slice();
                while !remaining.is_empty() {
                    match local.write(&attachment, remaining) {
                        Ok(0) => return Err(io_error(io::ErrorKind::WriteZero.into())),
                        Ok(written) => {
                            #[cfg(all(test, target_os = "macos"))]
                            pty.input_writes.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            remaining = &remaining[written..];
                        }
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            tokio::time::sleep(Duration::from_millis(5)).await;
                        }
                        Err(error) => return Err(io_error(error)),
                    }
                }
                Ok(Json(()))
            };
            tokio::time::timeout(Duration::from_secs(1), bytes).await.map_err(|_| {
                error(StatusCode::REQUEST_TIMEOUT, ErrorCode::TimedOut, "terminal write timed out")
            })?
        }
        PtyProcess::Hosted(hosted) => {
            let hosted = Arc::clone(hosted);
            let pty_ref = Arc::clone(&pty);
            let mut pending_size =
                input.size.map(|size| PtySize { rows: size.rows, cols: size.cols });
            let payload = input.bytes;
            let write_fut = async move {
                if payload.is_empty() {
                    if let Some(size) = pending_size {
                        let hosted = Arc::clone(&hosted);
                        tokio::task::spawn_blocking(move || {
                            hosted.write_and_resize(Some(size), &[])
                        })
                        .await
                        .map_err(|_| unavailable())?
                        .map_err(io_error)?;
                    }
                    return Ok(Json(()));
                }
                let mut offset = 0;
                while offset < payload.len() {
                    let hosted = Arc::clone(&hosted);
                    let chunk = payload[offset..].to_vec();
                    let size = pending_size.take();
                    let outcome =
                        tokio::task::spawn_blocking(move || hosted.write_and_resize(size, &chunk))
                            .await
                            .map_err(|_| unavailable())?;
                    match outcome {
                        Ok(0) => return Err(io_error(io::ErrorKind::WriteZero.into())),
                        Ok(written) => {
                            #[cfg(all(test, target_os = "macos"))]
                            pty_ref.input_writes.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            offset += written;
                        }
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            tokio::time::sleep(Duration::from_millis(5)).await;
                        }
                        Err(error) => return Err(io_error(error)),
                    }
                }
                Ok(Json(()))
            };
            tokio::time::timeout(Duration::from_secs(1), write_fut).await.map_err(|_| {
                error(StatusCode::REQUEST_TIMEOUT, ErrorCode::TimedOut, "terminal write timed out")
            })?
        }
    }
}

fn io_error(cause: io::Error) -> WorkbenchError {
    match cause.kind() {
        io::ErrorKind::InvalidInput => error(
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidRequest,
            "invalid terminal cursor or size",
        ),
        io::ErrorKind::BrokenPipe => {
            error(StatusCode::GONE, ErrorCode::Closed, "terminal has closed")
        }
        _ => error(StatusCode::SERVICE_UNAVAILABLE, ErrorCode::Disconnected, "terminal I/O failed"),
    }
}
