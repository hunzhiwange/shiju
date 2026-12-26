use super::*;

#[derive(Debug)]
pub(super) enum InternalEvent {
    Delta(String),
    SessionChanged { expected: String, actual: String },
}

#[derive(Debug, Clone)]
pub(super) struct AuthSelection {
    pub(super) method_id: String,
    pub(super) source: &'static str,
}

#[derive(Clone)]
pub(super) struct ActivePromptControl {
    pub(super) session_id: String,
    pub(super) cancel_tx: watch::Sender<bool>,
    pub(super) completed_rx: watch::Receiver<bool>,
    pub(super) approval_calls: Arc<Mutex<HashSet<String>>>,
    #[cfg(all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    pub(super) sigit_reads: Arc<Mutex<HashMap<String, PathBuf>>>,
}

impl ActivePromptControl {
    pub(super) fn new(
        session_id: String,
        cancel_tx: watch::Sender<bool>,
        completed_rx: watch::Receiver<bool>,
    ) -> Self {
        Self {
            session_id,
            cancel_tx,
            completed_rx,
            approval_calls: Arc::default(),
            #[cfg(all(
                target_os = "linux",
                target_env = "gnu",
                any(target_arch = "x86_64", target_arch = "aarch64")
            ))]
            sigit_reads: Arc::default(),
        }
    }

    pub(super) fn accepts_approvals(&self) -> bool {
        !*self.cancel_tx.borrow() && !*self.completed_rx.borrow()
    }
}

pub(super) struct AcpEventClient {
    #[cfg(all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    pub(super) sigit_skill: Option<Arc<super::sigit_skill::SkillAccess>>,
    pub(super) harn_read_only: bool,
    pub(super) sandboxed_native_io: bool,
    pub(super) aionrs_host_write: bool,
    pub(super) managed_workspace_io: bool,
    pub(super) claude_permissions: bool,
    pub(super) kimi_permissions: bool,
    pub(super) codebuddy_permissions: bool,
    pub(super) transient_permissions: bool,
    pub(super) reject_untyped_workflow_permissions: bool,
    pub(super) managed_gemini: bool,
    pub(super) managed_linux_iflow: bool,
    pub(super) droid_mcp_calls: Option<Mutex<HashSet<String>>>,
    pub(super) gemini_mcp_servers: HashSet<String>,
    pub(super) qwen_mcp_servers: HashSet<String>,
    pub(super) expected_session_id: Arc<Mutex<Option<String>>>,
    pub(super) event_tx: mpsc::UnboundedSender<InternalEvent>,
    pub(super) filesystem: FileSystemHandlers,
    pub(super) desktop_workspace: Option<PathBuf>,
    pub(super) active_prompt: Arc<Mutex<Option<ActivePromptControl>>>,
    pub(super) terminal_manager: TerminalManager,
    pub(super) permission_mode: PermissionMode,
    pub(super) non_interactive_permissions: Option<NonInteractivePermissionPolicy>,
    pub(super) permission_confirmation: Option<crate::PermissionConfirmation>,
    pub(super) managed_mcp_approval: Option<crate::ManagedMcpApproval>,
    pub(super) on_session_update: Option<SessionUpdateCallback>,
    pub(super) permission_stats: Arc<Mutex<PermissionStats>>,
    pub(super) cancelling_session_ids: Arc<Mutex<HashSet<String>>>,
}

pub(crate) struct ProcessHandles {
    pub(super) child: AgentChild,
    pub(super) stderr_task: Option<tokio::task::JoinHandle<String>>,
}

#[derive(Default)]
pub(super) struct AcpClientActorState {
    pub(super) handle: Option<AcpClientActorHandle>,
    pub(super) reusable_session_id: Option<String>,
    pub(super) lifecycle: AgentLifecycleSnapshot,
    pub(super) session_capabilities: Option<crate::SessionCapabilities>,
    pub(super) agent_version: Option<String>,
    pub(super) mcp_http: bool,
    pub(super) qwen_runtime_verified: bool,
    pub(super) qwen_confirmed_session: Option<String>,
    pub(super) claude_runtime_verified: bool,
    pub(super) claude_confirmed_session: Option<String>,
    pub(super) codex_runtime_verified: bool,
    pub(super) codex_confirmed_session: Option<String>,
    pub(super) iflow_acknowledged_mode: Option<(String, String)>,
    pub(super) config_order: Arc<Mutex<ConfigOrder>>,
    // Arbitrary config IDs must never clear pending approval or mode controls.
    pub(super) pending_native: HashSet<(String, String)>,
    pub(super) pending_controls: HashMap<(String, String), String>,
}

pub(super) struct AcpClientActorHandle {
    pub(super) command_tx: mpsc::UnboundedSender<ActorCommand>,
    pub(super) thread: Option<thread::JoinHandle<()>>,
}

pub(super) enum ActorChild {
    Harn(super::harn_linux::SessionLease),
    Process(AgentChild),
    Stakpak(super::stakpak_windows::SessionLease),
    Mimo(super::mimo_windows::SessionLease),
    Omp(super::omp_windows::SessionLease),
}
impl From<AgentChild> for ActorChild {
    fn from(child: AgentChild) -> Self {
        Self::Process(child)
    }
}
impl ActorChild {
    pub(super) fn id(&self) -> Option<u32> {
        match self {
            Self::Harn(lease) => lease.id(),
            Self::Process(child) => child.id(),
            Self::Stakpak(lease) => lease.id(),
            Self::Mimo(lease) => lease.id(),
            Self::Omp(lease) => lease.id(),
        }
    }
    pub(super) fn exited(&mut self) -> std::io::Result<bool> {
        match self {
            Self::Harn(lease) => Ok(lease.id().is_none()),
            Self::Stakpak(lease) => Ok(lease.id().is_none()),
            Self::Mimo(lease) => Ok(lease.id().is_none()),
            Self::Omp(lease) => Ok(lease.id().is_none()),
            Self::Process(child) => {
                #[cfg(target_os = "linux")]
                {
                    child.id().map_or(Ok(true), linux_child_has_exited)
                }
                #[cfg(not(target_os = "linux"))]
                {
                    child.try_wait().map(|status| status.is_some())
                }
            }
        }
    }
}

pub(super) struct ActorRuntime {
    pub(super) cwd: PathBuf,
    pub(super) child: ActorChild,
    pub(super) stderr_task: Option<tokio::task::JoinHandle<String>>,
    pub(super) expected_session_id: Arc<Mutex<Option<String>>>,
    pub(super) event_rx: mpsc::UnboundedReceiver<InternalEvent>,
    pub(super) conn: acp::ClientSideConnection,
    pub(super) prompt_capabilities: acp::PromptCapabilities,
    pub(super) io_closed_rx: oneshot::Receiver<()>,
    pub(super) io_task: tokio::task::JoinHandle<()>,
}

pub(super) enum ActorCommand {
    CreateSession {
        cwd: PathBuf,
        response_tx: oneshot::Sender<Result<SessionInfo, AcpError>>,
    },
    LoadSession {
        session_id: String,
        cwd: PathBuf,
        response_tx: oneshot::Sender<Result<SessionInfo, AcpError>>,
    },
    ResumeSession {
        session_id: String,
        cwd: PathBuf,
        response_tx: oneshot::Sender<Result<SessionInfo, AcpError>>,
    },
    SetSessionMode {
        session_id: String,
        cwd: PathBuf,
        mode_id: String,
        response_tx: oneshot::Sender<Result<(), AcpError>>,
    },
    SetSessionConfigOption {
        session_id: String,
        cwd: PathBuf,
        option_name: String,
        value_id: String,
        response_tx: oneshot::Sender<Result<acp::SetSessionConfigOptionResponse, AcpError>>,
    },
    SetSessionConfigValue {
        session_id: String,
        cwd: PathBuf,
        option_name: String,
        value: acp::SessionConfigOptionValue,
        response_tx: oneshot::Sender<Result<acp::SetSessionConfigOptionResponse, AcpError>>,
    },
    SetSessionModel {
        session_id: String,
        cwd: PathBuf,
        model: String,
        response_tx: oneshot::Sender<Result<crate::ModelControlEvidence, AcpError>>,
    },
    RunPrompt {
        request: PromptRequest,
        event_tx: mpsc::UnboundedSender<PromptEvent>,
        response_tx: oneshot::Sender<Result<PromptResult, AcpError>>,
    },
    Close {
        response_tx: oneshot::Sender<()>,
    },
}

#[derive(Clone, Default)]
pub(super) struct ChildExitSummary {
    pub(super) exit_code: Option<i32>,
    pub(super) signal: Option<String>,
}

#[derive(Default)]
pub(crate) struct FinalizedChild {
    pub(super) summary: ChildExitSummary,
    pub(super) stderr_output: String,
}

#[derive(Default)]
pub(super) struct ConfigOrder {
    pub(super) active: bool,
    pub(super) session: String,
    pub(super) request: Option<Value>,
    pub(super) replied: bool,
    pub(super) queued_before_reply: usize,
    pub(super) newer_update: bool,
}

#[derive(Clone)]
pub(super) struct MessageTap {
    pub(super) config_order: Option<Arc<Mutex<ConfigOrder>>>,
    pub(super) direction: AcpMessageDirection,
    pub(super) on_message: Option<AcpMessageCallback>,
    pub(super) on_output_message: Option<AcpMessageCallback>,
    pub(super) buffer: Vec<u8>,
}

pub(super) struct TappedReader<R> {
    pub(super) inner: R,
    pub(super) tap: MessageTap,
}

pub(super) struct TappedWriter<W> {
    pub(super) inner: W,
    pub(super) tap: MessageTap,
}
