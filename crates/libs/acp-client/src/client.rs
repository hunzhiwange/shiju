//! ACP 客户端门面。
//!
//! 该模块提供面向上层调用方的 `AcpClient`，负责配置 ACP 代理进程、
//! 管理后台 actor 线程、转发会话控制请求，并暴露提示词执行、取消、
//! 权限统计和生命周期查询等能力。具体的 actor 循环、事件回调和辅助函数
//! 拆分到 `client/*` 子模块中。

use std::collections::{HashMap, HashSet};
use std::error::Error as StdError;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::thread;

use agent_client_protocol::{self as acp, Agent as _};
use parking_lot::Mutex;
use serde_json::{Map, Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
#[cfg(not(windows))]
use tokio::process::Child;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Duration, timeout};
use tokio_util::compat::{TokioAsyncReadCompatExt, TokioAsyncWriteCompatExt};

use crate::acp_jsonrpc::is_acp_json_rpc_message;
use crate::error::AcpError;
use crate::filesystem::{FileSystemHandlers, FileSystemHandlersOptions};
use crate::permissions::{
    PermissionDecision, classify_permission_decision, resolve_permission_request,
};
use crate::session_persistence::iso_now;
use acp_lifecycle::AgentLifecycleSnapshot;
use crate::spawn_command_options::build_spawn_command;
use crate::terminal::{TerminalManager, TerminalManagerOptions};
use crate::types::{
    AcpAgentConfig, AcpJsonRpcMessage, AcpMessageCallback, AcpMessageDirection, AcpSessionOptions,
    AuthPolicy, ClientOperationCallback, NonInteractivePermissionPolicy, PermissionMode,
    PermissionStats, PromptEvent, PromptRequest, PromptResult, PromptUsage, SessionInfo,
    SessionStrategy, SessionUpdateCallback,
};

#[path = "client/access_policy.rs"]
mod access_policy;
#[path = "client/access_restore.rs"]
mod access_restore;
#[path = "client/active_prompt.rs"]
mod active_prompt;
#[path = "client/actor.rs"]
mod actor;
#[path = "client/actor_handle.rs"]
mod actor_handle;
#[path = "client/auth.rs"]
mod auth;
#[path = "client/auth_env.rs"]
mod auth_env;
#[path = "client/builder.rs"]
mod builder;
#[path = "client/client_error.rs"]
mod client_error;
#[path = "client/codebuddy_access.rs"]
mod codebuddy_access;
#[path = "client/commands.rs"]
mod commands;
#[path = "client/error_context.rs"]
mod error_context;
#[path = "client/event_client.rs"]
mod event_client;
#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod sigit_skill;
#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub use sigit_skill::SigitSkillSnapshot;
#[path = "client/goose_access.rs"]
mod goose_access;
#[path = "client/helpers.rs"]
mod helpers;
#[path = "client/hermes_access.rs"]
mod hermes_access;
#[path = "client/iflow_access.rs"]
mod iflow_access;
#[path = "client/kimi_access.rs"]
mod kimi_access;
#[path = "client/lifecycle.rs"]
mod lifecycle;
#[path = "client/message_io.rs"]
mod message_io;
#[path = "client/nova_io.rs"]
mod nova_io;
mod harn_linux;
pub use harn_linux::HarnLinuxSession;
mod stakpak_windows;
mod mimo_windows;
mod omp_windows;
pub use omp_windows::OmpWindowsSession;
pub use mimo_windows::MimoWindowsSession;
pub use stakpak_windows::StakpakWindowsSession;
#[path = "client/process.rs"]
mod process;
mod kilocode_sandbox;
pub use kilocode_sandbox::KilocodeSandbox;
mod hermes_sandbox;
mod auggie_sandbox;
pub use auggie_sandbox::AuggieSandbox;
pub use hermes_sandbox::HermesSandbox;
mod droid_sandbox;
pub use droid_sandbox::DroidSandbox;
#[path = "client/opencode_sandbox.rs"]
mod opencode_sandbox;
mod openclaw_sandbox;
pub use openclaw_sandbox::OpenClawSandbox;
pub use opencode_sandbox::OpenCodeSandbox;
#[path = "client/process_signals.rs"]
mod process_signals;
#[path = "client/prompt_controls.rs"]
mod prompt_controls;
#[path = "client/prompt_loop.rs"]
mod prompt_loop;
#[path = "client/prompt_mapping.rs"]
mod prompt_mapping;
#[path = "client/protocol.rs"]
mod protocol;
#[path = "client/qwen_launch.rs"]
mod qwen_launch;
#[path = "client/dimcode_access.rs"]
mod dimcode_access;
#[path = "client/qoder_access.rs"]
mod qoder_access;
#[path = "client/runtime.rs"]
mod runtime;
#[path = "client/session_control.rs"]
mod session_control;
#[path = "client/session_meta.rs"]
mod session_meta;
#[path = "client/state.rs"]
mod state;
#[path = "client/timeout_messages.rs"]
mod timeout_messages;
#[path = "client/vibe_access.rs"]
mod vibe_access;

#[cfg(test)]
#[path = "client/active_prompt_tests.rs"]
mod active_prompt_tests;
#[cfg(test)]
#[path = "client/actor_handle_tests.rs"]
mod actor_handle_tests;
#[cfg(test)]
#[path = "client/auth_env_tests.rs"]
mod auth_env_tests;
#[cfg(test)]
#[path = "client/auth_tests.rs"]
mod auth_tests;
#[cfg(test)]
#[path = "client/builder_tests.rs"]
mod builder_tests;
#[cfg(test)]
#[path = "client/client_error_tests.rs"]
mod client_error_tests;
#[cfg(test)]
#[path = "client/commands_tests.rs"]
mod commands_tests;
#[cfg(test)]
#[path = "client/error_context_tests.rs"]
mod error_context_tests;
#[cfg(test)]
#[path = "client/event_client_tests.rs"]
mod event_client_tests;
#[cfg(test)]
#[path = "client/helpers_tests.rs"]
mod helpers_tests;
#[cfg(test)]
#[path = "client/lifecycle_tests.rs"]
mod lifecycle_tests;
#[cfg(test)]
#[path = "client/message_io_tests.rs"]
mod message_io_tests;
#[cfg(test)]
#[path = "client/process_signals_tests.rs"]
mod process_signals_tests;
#[cfg(test)]
#[path = "client/process_tests.rs"]
mod process_tests;
#[cfg(test)]
#[path = "client/prompt_loop_tests.rs"]
mod prompt_loop_tests;
#[cfg(test)]
#[path = "client/prompt_mapping_tests.rs"]
mod prompt_mapping_tests;
#[cfg(test)]
#[path = "client/protocol_tests.rs"]
mod protocol_tests;
#[cfg(test)]
#[path = "client/runtime_tests.rs"]
mod runtime_tests;
#[cfg(test)]
#[path = "client/session_control_tests.rs"]
mod session_control_tests;
#[cfg(test)]
#[path = "client/session_meta_tests.rs"]
mod session_meta_tests;
#[cfg(test)]
#[path = "client/timeout_messages_tests.rs"]
mod timeout_messages_tests;

use self::helpers::*;
use self::state::*;

const DEFAULT_ACTOR_IDLE_TIMEOUT: Duration = Duration::from_secs(60);

/// Lifetime ownership of a mounted skill view, retained until client shutdown.
pub trait SkillMountLease: Send + Sync {}
impl<T: Send + Sync> SkillMountLease for T {}

/// Request-owned host paths for the managed Linux VT Code sandbox.
#[derive(Clone)]
pub struct VtcodeLinuxSandbox {
    pub relay_socket: PathBuf,
    pub model_config: PathBuf,
}

/// ACP 客户端的可复用句柄。
///
/// 该类型是上层与 ACP 代理交互的主要入口。它持有启动配置、权限策略、
/// 回调和后台 actor 状态；克隆句柄会共享同一个 actor 状态和当前提示词控制。
#[derive(Clone)]
pub struct AcpClient {
    harn_linux: Arc<Mutex<Option<HarnLinuxSession>>>,
    stakpak_windows: Arc<Mutex<Option<StakpakWindowsSession>>>,
    mimo_windows: Arc<Mutex<Option<MimoWindowsSession>>>,
    omp_windows: Arc<Mutex<Option<OmpWindowsSession>>>,
    auggie_sandbox: Option<AuggieSandbox>,
    hermes_sandbox: Option<HermesSandbox>,
    droid_sandbox: Option<DroidSandbox>,
    kilocode_sandbox: Option<KilocodeSandbox>,
    opencode_sandbox: Option<OpenCodeSandbox>,
    openclaw_sandbox: Option<OpenClawSandbox>,
    vtcode_linux_sandbox: Option<VtcodeLinuxSandbox>,
    agent_name: String,
    config: AcpAgentConfig,
    client_name: String,
    client_version: String,
    mcp_servers: Vec<acp::McpServer>,
    workflow_mcp: Option<acp::McpServerHttp>,
    permission_mode: PermissionMode,
    full_access: bool,
    non_interactive_permissions: Option<NonInteractivePermissionPolicy>,
    permission_confirmation: Option<crate::PermissionConfirmation>,
    managed_mcp_approval: Option<crate::ManagedMcpApproval>,
    auth_credentials: HashMap<String, String>,
    auth_policy: AuthPolicy,
    session_options: Option<AcpSessionOptions>,
    skill_mounts: Option<crate::SessionMountSelection>,
    skill_mount_lease: Option<Arc<dyn SkillMountLease>>,
    #[cfg(all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    sigit_skill: Option<Arc<sigit_skill::SkillAccess>>,
    verbose: bool,
    on_acp_message: Option<AcpMessageCallback>,
    on_acp_output_message: Option<AcpMessageCallback>,
    on_session_update: Option<SessionUpdateCallback>,
    on_client_operation: Option<ClientOperationCallback>,
    permission_stats: Arc<Mutex<PermissionStats>>,
    active_prompt: Arc<Mutex<Option<ActivePromptControl>>>,
    desktop_workspace: Option<PathBuf>,
    cancelling_session_ids: Arc<Mutex<HashSet<String>>>,
    actor_state: Arc<Mutex<AcpClientActorState>>,
    actor_idle_timeout: Duration,
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;

pub use lifecycle::ConnectionDiagnostic;

#[cfg(test)]
#[path = "client/junie_tests.rs"]
mod junie_tests;
#[cfg(test)]
#[path = "client/harn_tests.rs"]
mod harn_tests;
