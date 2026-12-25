#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub(crate) use config::preflight_linux_reviewed_mcp;
#[allow(unused_imports)]
pub(crate) use config::{
    build_acp_command_line, lookup_acp_command, normalize_acp_agent_config, parse_acp_options,
};
#[allow(unused_imports)]
pub(crate) use replay::{build_replay_prompt, parse_replay_strategy};
#[allow(unused_imports)]
pub(crate) use request::do_stream_request_acp;
#[allow(unused_imports)]
pub(crate) use session::{acp_session_name, missing_session_error};
#[allow(unused_imports)]
pub(crate) use updates::{
    extract_delta_from_acp_message, extract_reasoning_delta_from_acp_message,
    extract_tool_call_from_acp_message,
};

use super::types::{Error, StreamEvent};

mod approval;
mod config;
pub(crate) mod controls;
mod fork_replay;
pub(super) mod lifecycle;
mod model_source;
mod replay;
pub(super) mod request;
#[cfg(target_os = "macos")]
pub(crate) use request::RuntimeHost as AcpRuntimeHost;
mod session;
mod skill_mounts;
mod updates;
#[cfg(not(target_arch = "wasm32"))]
mod workflow_mcp;

#[cfg(test)]
use llm_runtime::acp::cache::ACP_CLIENT_CACHE;

#[cfg(test)]
use llm_runtime::acp::session::CachedAcpClientEntry;

pub(super) type ParsedAcpOptions =
    llm_runtime::acp::options::ParsedAcpOptions<skill_mounts::MountedSkills>;
#[cfg(any(test, target_arch = "wasm32"))]
pub(super) use llm_runtime::acp::options::AcpReplayStrategy;

pub(crate) mod source_selection;
