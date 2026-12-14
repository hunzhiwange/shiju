use channel_types as traits;
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}};
use anyhow::{Context, Result};
use serde::Serialize;
use vw_api_transport::id::{ProjectId, ProjectScope, TenantScope};
use tokio_util::sync::CancellationToken;
#[derive(Clone)]
pub struct InFlightSenderTaskState {
    pub task_id: u64,
    pub cancellation: CancellationToken,
    pub completion: Arc<InFlightTaskCompletion>,
}

pub struct InFlightTaskCompletion {
    pub done: AtomicBool,
    pub notify: tokio::sync::Notify,
}

impl Default for InFlightTaskCompletion {
    fn default() -> Self {
        Self::new()
    }
}

impl InFlightTaskCompletion {
    pub fn new() -> Self {
        Self { done: AtomicBool::new(false), notify: tokio::sync::Notify::new() }
    }

    pub fn mark_done(&self) {
        self.done.store(true, Ordering::Release);
        self.notify.notify_waiters();
    }

    pub async fn wait(&self) {
        let notified = self.notify.notified();
        if !self.done.load(Ordering::Acquire) {
            notified.await;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct ChannelChatScope {
    pub tenant: TenantScope,
    pub channel: String,
    pub instance: String,
    pub reply_target: String,
    pub thread: Option<String>,
    pub sender: String,
}

impl ChannelChatScope {
    pub fn from_message(msg: &traits::ChannelMessage, tenant: TenantScope) -> Self {
        Self {
            tenant,
            channel: msg.channel.clone(),
            instance: msg.instance_id.clone(),
            reply_target: msg.reply_target.clone(),
            thread: if msg.channel == "qq" { None } else { msg.thread_ts.clone() },
            sender: msg.sender.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct ChannelMessageScope {
    pub chat: ChannelChatScope,
    pub project: String,
}

impl ChannelMessageScope {
    pub fn key(&self) -> String {
        serde_json::to_string(self).expect("channel scope contains only serializable fields")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelProjectSource {
    Chat,
    Instance,
    Workspace,
}

#[derive(Debug, Clone)]
pub struct ChannelMessageSnapshot {
    pub scope: ChannelMessageScope,
    pub directory: PathBuf,
    pub project: agent_project::Info,
    pub source: ChannelProjectSource,
    pub execution: Option<config_channels::ChannelExecutionConfig>,
}

#[derive(Default, Clone)]
pub struct ChannelProjectState {
    pub tenant: TenantScope,
    pub config: agent_config::schema::ChannelsConfig,
    pub selections: HashMap<ChannelChatScope, String>,
    pub active: HashMap<ChannelChatScope, InFlightSenderTaskState>,
    pub gates: HashMap<ChannelChatScope, std::sync::Weak<tokio::sync::RwLock<()>>>,
}


pub async fn resolve_channel_message_snapshot(
    project_state: &Mutex<ChannelProjectState>,
    message_snapshot: Option<&ChannelMessageSnapshot>,
    workspace_dir: &Path,
    msg: &traits::ChannelMessage,
) -> Result<ChannelMessageSnapshot> {
    let chat = ChannelChatScope::from_message(msg, project_state.lock().unwrap_or_else(|e| e.into_inner()).tenant.clone());
    if let Some(snapshot) = message_snapshot {
        anyhow::ensure!(snapshot.scope.chat == chat, "channel message snapshot identity mismatch");
        return Ok(snapshot.clone());
    }
    let (selected, source, fallback, execution) = {
        let state = project_state.lock().unwrap_or_else(|e| e.into_inner());
        let instance_key = format!("{}:{}", chat.channel, chat.instance);
        let (selected, source) = if let Some(id) = state.selections.get(&chat) {
            (Some(id.clone()), ChannelProjectSource::Chat)
        } else if let Some(id) = state.config.instance_default_projects.get(&instance_key) {
            (Some(id.clone()), ChannelProjectSource::Instance)
        } else {
            (None, ChannelProjectSource::Workspace)
        };
        (
            selected,
            source,
            state.config.project_dir.clone(),
            state.config.instance_execution.get(&instance_key).cloned(),
        )
    };
    let (project, directory) = if let Some(id) = selected {
        let scope = ProjectScope::new(chat.tenant.clone(), ProjectId::from(id.clone()))?;
        let info = agent_project::get(&scope).await?.ok_or_else(|| {
            anyhow::anyhow!("channel project is not registered in this tenant: {id}")
        })?;
        let directory = std::fs::canonicalize(&info.worktree)
            .with_context(|| format!("channel project directory unavailable: {id}"))?;
        (info, directory)
    } else {
        let directory = std::fs::canonicalize(fallback.as_deref().unwrap_or(workspace_dir))
            .context("channel workspace directory unavailable")?;
        let projects = agent_project::list(&chat.tenant).await?;
        let info = projects
            .into_iter()
            .find(|info| {
                std::iter::once(&info.worktree)
                    .chain(info.sandboxes.iter())
                    .any(|path| std::fs::canonicalize(path).is_ok_and(|path| path == directory))
            })
            .ok_or_else(|| anyhow::anyhow!("channel workspace is not a registered project"))?;
        (info, directory)
    };
    anyhow::ensure!(directory.is_dir(), "channel project directory is not a directory");
    Ok(ChannelMessageSnapshot {
        scope: ChannelMessageScope { chat, project: project.id.clone() },
        directory,
        project,
        source,
        execution,
    })
}

pub fn channel_instance_key(channel: &str, instance: &str) -> String {
    serde_json::to_string(&(channel, instance)).expect("serializable channel identity")
}

pub fn channel_chat_gate(
    project_state: &Mutex<ChannelProjectState>,
    msg: &traits::ChannelMessage,
) -> Arc<tokio::sync::RwLock<()>> {
    let tenant = project_state.lock().unwrap_or_else(|e| e.into_inner()).tenant.clone();
    let chat = ChannelChatScope::from_message(msg, tenant);
    let mut state = project_state.lock().unwrap_or_else(|e| e.into_inner());
    state.gates.retain(|_, gate| gate.strong_count() > 0);
    if let Some(gate) = state.gates.get(&chat).and_then(std::sync::Weak::upgrade) {
        return gate;
    }
    let gate = Arc::new(tokio::sync::RwLock::new(()));
    state.gates.insert(chat, Arc::downgrade(&gate));
    gate
}

use crate::runtime_state::ChannelRuntimeContext;
use channel_types::Channel;

pub fn scoped_history_key(
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
    tenant: TenantScope,
) -> String {
    ctx.message_snapshot
        .as_ref()
        .map_or_else(|| crate::history::conversation_history_key(msg, tenant), |snapshot| snapshot.scope.key())
}

pub fn channel_project_directory(ctx: &ChannelRuntimeContext) -> PathBuf {
    ctx.message_snapshot.as_ref().map_or_else(
        || {
            ctx.project_state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .config
                .project_dir
                .clone()
                .unwrap_or_else(|| ctx.workspace_dir.as_ref().clone())
        },
        |snapshot| snapshot.directory.clone(),
    )
}

pub fn channel_for_message(
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
) -> Option<Arc<dyn Channel>> {
    ctx.channels_by_name
        .get(&channel_instance_key(&msg.channel, &msg.instance_id))
        .or_else(|| {
            (msg.instance_id == "default").then(|| ctx.channels_by_name.get(&msg.channel)).flatten()
        })
        .cloned()
}

pub fn channel_chat_scope(
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
) -> ChannelChatScope {
    let tenant = ctx.project_state.lock().unwrap_or_else(|e| e.into_inner()).tenant.clone();
    ChannelChatScope::from_message(msg, tenant)
}
