pub mod cli;
#[cfg(not(target_arch = "wasm32"))]
pub mod dingtalk;
#[cfg(not(target_arch = "wasm32"))]
pub mod email_channel;
#[cfg(feature = "channel-lark")]
pub mod lark;
pub(crate) mod markdown_chunk;
pub(crate) mod outbound_delivery;
#[cfg(not(target_arch = "wasm32"))]
pub mod qq;
pub mod traits;
#[cfg(not(target_arch = "wasm32"))]
pub mod wechat;
#[cfg(not(target_arch = "wasm32"))]
pub mod wecom;

pub use cli::CliChannel;
#[cfg(not(target_arch = "wasm32"))]
pub use dingtalk::DingTalkChannel;
#[cfg(not(target_arch = "wasm32"))]
pub use email_channel::EmailChannel;
#[cfg(feature = "channel-lark")]
pub use lark::LarkChannel;
#[cfg(not(target_arch = "wasm32"))]
pub use qq::QQChannel;
pub use channel_types::{Channel, SendMessage};
#[cfg(not(target_arch = "wasm32"))]
pub use wechat::WeChatChannel;
#[cfg(not(target_arch = "wasm32"))]
pub use wecom::WeComChannel;

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_support::config;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_runtime::format;
pub(crate) mod history;
mod http;
pub(crate) mod manager;
pub(crate) mod outbound_format;
pub(crate) mod prompt;
pub(crate) mod routing;
pub(crate) mod runtime_command;
pub(crate) mod scope;
pub(crate) mod session;

#[cfg(any(test, target_arch = "wasm32"))]
use crate::app::agent::memory::MemoryCategory;
use crate::app::agent::skills;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use config::*;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use format::*;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use history::*;
pub use manager::*;
pub use prompt::*;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use routing::*;
pub(crate) use runtime_command::*;
pub(crate) use scope::*;
pub(crate) use session::*;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;

#[cfg(all(not(test), not(target_arch = "wasm32")))]
use crate::app::agent::agent::loop_::scrub_credentials;
#[cfg(any(test, target_arch = "wasm32"))]
use crate::app::agent::agent::loop_::{
    build_shell_policy_instructions, scrub_credentials,
};
#[cfg(any(test, target_arch = "wasm32"))]
use crate::app::agent::approval::{ApprovalManager, ApprovalResponse, PendingApprovalError};
#[cfg(any(test, target_arch = "wasm32"))]
use crate::app::agent::config::schema::apply_env_overrides;
#[cfg(all(not(test), not(target_arch = "wasm32")))]
use crate::app::agent::config::Config;
#[cfg(any(test, target_arch = "wasm32"))]
use crate::app::agent::config::Config;
#[cfg(any(test, target_arch = "wasm32"))]
use crate::app::agent::memory::{self, Memory};
#[cfg(any(test, target_arch = "wasm32"))]
use crate::app::agent::observability::{self, Observer, runtime_trace};
#[cfg(any(test, target_arch = "wasm32"))]
use crate::app::agent::provider::provider;
use model_types::ChatMessage;
#[cfg(any(test, target_arch = "wasm32"))]
use model_types::Provider;
#[cfg(any(test, target_arch = "wasm32"))]
use crate::app::agent::runtime;
#[cfg(any(test, target_arch = "wasm32"))]
use crate::app::agent::security::SecurityPolicy;
#[cfg(any(test, target_arch = "wasm32"))]
use crate::app::agent::tools::Tool;
#[cfg(any(test, target_arch = "wasm32"))]
use crate::app::agent::util::truncate_with_ellipsis;
#[cfg(all(not(test), not(target_arch = "wasm32")))]
use anyhow::Result;
#[cfg(any(test, target_arch = "wasm32"))]
use anyhow::{Context, Result};
#[cfg(all(not(test), not(target_arch = "wasm32")))]
use std::collections::HashMap;
#[cfg(any(test, target_arch = "wasm32"))]
use std::collections::{HashMap, HashSet};
#[cfg(any(test, target_arch = "wasm32"))]
use std::fmt::Write;
use std::path::{Path, PathBuf};
#[cfg(any(test, target_arch = "wasm32"))]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(all(not(test), not(target_arch = "wasm32")))]
use std::sync::Arc;
#[cfg(any(test, target_arch = "wasm32"))]
use std::sync::{Arc, Mutex, OnceLock};
#[cfg(all(not(test), not(target_arch = "wasm32")))]
use std::time::Instant;
#[cfg(any(test, target_arch = "wasm32"))]
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

const AUTOSAVE_MIN_MESSAGE_CHARS: usize = 20;

const DEFAULT_CHANNEL_INITIAL_BACKOFF_SECS: u64 = 2;

const DEFAULT_CHANNEL_MAX_BACKOFF_SECS: u64 = 60;

const CHANNEL_MESSAGE_TIMEOUT_SECS: u64 = 300;

const CHANNEL_PARALLELISM_PER_CHANNEL: usize = 4;

const CHANNEL_MIN_IN_FLIGHT_MESSAGES: usize = 8;

const CHANNEL_MAX_IN_FLIGHT_MESSAGES: usize = 64;

const CHANNEL_HOOK_MAX_OUTBOUND_CHARS: usize = 20_000;

const APPROVAL_ALL_TOOLS_ONCE_TOKEN: &str = "__all_tools_once__";

const SYSTEMD_STATUS_ARGS: [&str; 3] = ["--user", "is-active", "vibewindow.service"];

const SYSTEMD_RESTART_ARGS: [&str; 3] = ["--user", "restart", "vibewindow.service"];

const OPENRC_STATUS_ARGS: [&str; 2] = ["vibewindow", "status"];

const OPENRC_RESTART_ARGS: [&str; 2] = ["vibewindow", "restart"];

pub use channel_runtime::ChannelCommands;

pub(crate) use channel_support::routing::ChannelRouteSelection;

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_support::config::{
    ChannelRuntimeDefaults, ConfigFileStamp, RuntimeAutonomyPolicy, RuntimeConfigState,
};

pub use channel_support::runtime_state::ChannelRuntimeContext;

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_support::scope::{InFlightSenderTaskState, InFlightTaskCompletion};

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_runtime::ChannelHealthState;

pub(crate) use channel_runtime::ConfiguredChannel;

#[cfg(not(target_arch = "wasm32"))]
use channel_support::blocking::block_on_future;

#[cfg(test)]
include!("scope_delivery_tests.rs");

#[cfg(test)]
#[path = "../../../libs/channel-runtime/src/runtime_command/project_commands_tests.rs"]
mod channel_project_select_tests;

#[cfg(test)]
#[path = "runtime_command/command_tests.rs"]
mod channel_command_catalog_tests;

#[cfg(test)]
include!("channel_session_lifecycle_tests.rs");

#[cfg(test)]
#[path = "runtime_command/history_commands_tests.rs"]
mod channel_session_history_tests;

#[cfg(test)]
#[path = "dispatch_tests.rs"]
mod dispatch_tests;

#[cfg(test)]
#[path = "dispatch_cancel_tests.rs"]
mod channel_command_cancel_dispatch_tests;

#[cfg(test)]
include!("tests/message_dispatch.rs");

mod session_turn;
