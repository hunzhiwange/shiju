use tool_types::{Tool, ToolCallResult, ToolRenderHint, ToolResult, ToolSpec};
use config_agent::{DelegateAgentConfig, MAX_PARALLEL_SUBAGENTS};
use tool_context::context::current_tool_use_context;
use session_port::child_agent::{ChildAgentFollowup, ChildAgentRunInput, ChildAgentTerminalState, ForkTurns, ChildAgentRunResult, ChildFollowupScope, WaitCondition};
use crate::ports::{AgentHost, ChildCoordinator, ChildRun, ChildStreamExecutor};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, oneshot};
use tokio_util::sync::CancellationToken;
use tokio::sync::Semaphore;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentToolChildSessionCreated {
    pub parent_session_id: String,
    pub child_session_id: String,
    pub agent: String,
    pub task: String,
}

pub type AgentToolChildSessionCreatedCallback =
    Arc<dyn Fn(AgentToolChildSessionCreated) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentToolAction {
    Launch,
    Run,
    Status,
    Wait,
    Stop,
    SendMessage,
    FollowupTask,
    ListAgents,
}

/// Typed input for a trusted host. These fields never extend the model's tool schema.
#[derive(Clone, Copy)]
pub struct ChildTurnRequest<'a> {
    pub agent: &'a str,
    pub prompt: &'a str,
    pub context: Option<&'a str>,
    pub fork_turns: ForkTurns,
}

#[derive(Clone, Copy, Default)]
pub enum ChildToolPolicy {
    #[default]
    Inherit,
    ReadOnly,
    NonRecursive,
}

#[derive(Clone, Copy, Default)]
pub struct ChildToolScope<'a> {
    pub policy: ChildToolPolicy,
    /// None keeps the policy intersection. Some(&[]) denies every tool.
    pub tools: Option<&'a [String]>,
}

impl ChildToolScope<'_> {
    fn narrow<C: tool_context::host::ContextHost>(
        self,
        parent: &tool_context::context::ToolUseContext<C>,
        tools: &mut Vec<String>,
    ) {
        tools.retain(|id| {
            // Only direct file operations are known not to dispatch arbitrary other tools.
            let permitted = match self.policy {
                ChildToolPolicy::Inherit => true,
                ChildToolPolicy::ReadOnly => matches!(id.as_str(), "file_read" | "glob" | "grep"),
                ChildToolPolicy::NonRecursive => matches!(
                    id.as_str(),
                    "file_read" | "glob" | "grep" | "file_write" | "file_edit"
                ),
            };
            permitted
                && self.tools.is_none_or(|ids| ids.contains(id))
                && parent.tool_is_delegable(id)
        });
    }
}

/// Dropping the handle or its wait future cancels the turn.
#[must_use]
pub struct RunningChildTurn {
    created: AgentToolChildSessionCreated,
    receiver: oneshot::Receiver<anyhow::Result<ChildAgentRunResult>>,
    cancellation: CancellationToken,
    guard: tokio_util::sync::DropGuard,
}

impl RunningChildTurn {
    pub fn child_session_id(&self) -> &str {
        &self.created.child_session_id
    }

    pub fn cancel(&self) {
        self.cancellation.cancel();
    }

    pub async fn wait(self) -> anyhow::Result<ChildAgentRunResult> {
        let result = self
            .receiver
            .await
            .map_err(|_| anyhow::anyhow!("child runtime ended before its first turn"))??;
        anyhow::ensure!(
            result.child_session_id == self.created.child_session_id,
            "child session mismatch"
        );
        self.guard.disarm();
        Ok(result)
    }
}

struct FirstTurn {
    single_turn: bool,
    result: oneshot::Sender<anyhow::Result<ChildAgentRunResult>>,
    abandoned: CancellationToken,
}

struct PreparedChildRun<H: AgentHost> {
    parent_session_id: String,
    agent: String,
    task: String,
    created: H::Run,
}

impl<H: AgentHost> PreparedChildRun<H> {
    fn event(&self) -> AgentToolChildSessionCreated {
        AgentToolChildSessionCreated {
            parent_session_id: self.parent_session_id.clone(),
            child_session_id: self.created.child_session_id().to_owned(),
            agent: self.agent.clone(),
            task: self.task.clone(),
        }
    }
}

#[doc(hidden)]
pub struct ChildExecutionGuard<C: ChildCoordinator> {
    coordinator: C,
    parent: String,
    child: String,
    permit: Arc<std::sync::Mutex<Option<OwnedSemaphorePermit>>>,
}

impl<C: ChildCoordinator> ChildExecutionGuard<C> {
    pub fn new(
        coordinator: C,
        parent: String,
        child: String,
        permit: OwnedSemaphorePermit,
    ) -> Self {
        let permit = coordinator.track_execution(&child, permit);
        Self { coordinator, parent, child, permit }
    }
}

impl<C: ChildCoordinator> Drop for ChildExecutionGuard<C> {
    fn drop(&mut self) {
        let _ =
            self.coordinator.cancel_descendants(&self.parent, std::slice::from_ref(&self.child));
        self.coordinator.finish_execution(&self.child);
        self.permit.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

pub struct AgentTool<H: AgentHost> {
    agents: Arc<HashMap<String, DelegateAgentConfig>>,
    parent_session_id: Option<String>,
    workspace_dir: std::path::PathBuf,
    parallelism: Option<Arc<Semaphore>>,
    coordinator: H::Coordinator,
    child_agent_stream_executor: Option<ChildStreamExecutor<H::Error>>,
    child_session_created: Option<AgentToolChildSessionCreatedCallback>,
}

impl<H: AgentHost> AgentTool<H> {
    #[doc(hidden)]
    pub fn coordinator(&self) -> &H::Coordinator { &self.coordinator }

    fn capacity(&self) -> anyhow::Result<Arc<tokio::sync::Semaphore>> {
        if let Some(capacity) = &self.parallelism {
            return Ok(capacity.clone());
        }
        Ok(self.coordinator.team_capacity(self.parent_session_id()?))
    }

    fn inherited_model_ref() -> Option<String> {
        let context = current_tool_use_context::<H::Context>()?;
        let model = context.model()?.trim();
        if model.is_empty() {
            return None;
        }
        let provider = context.provider().map(str::trim).filter(|value| !value.is_empty());
        Some(match provider {
            Some(provider) => format!("{provider}/{model}"),
            None => model.to_string(),
        })
    }

    #[doc(hidden)]
    pub fn model_for_child_request(agent_config: &DelegateAgentConfig) -> Option<String> {
        if agent_config.force_model_selection && agent_config.has_complete_model_binding() {
            return H::resolve_model_ref(agent_config);
        }
        Self::inherited_model_ref()
    }

    pub fn new(
        agents: HashMap<String, DelegateAgentConfig>,
        parent_session_id: Option<String>,
        workspace_dir: std::path::PathBuf,
    ) -> Self {
        Self {
            agents: Arc::new(agents),
            parent_session_id,
            workspace_dir: H::normalize_path(workspace_dir),
            parallelism: None,
            coordinator: H::coordinator(),
            child_agent_stream_executor: None,
            child_session_created: None,
        }
    }

    #[doc(hidden)]
    pub fn with_max_parallel_subagents(mut self, max_parallel: usize) -> Self {
        self.parallelism =
            Some(Arc::new(Semaphore::new(max_parallel.clamp(1, MAX_PARALLEL_SUBAGENTS))));
        self
    }

    #[doc(hidden)]
    pub fn with_child_agent_stream_executor(mut self, executor: ChildStreamExecutor<H::Error>) -> Self {
        self.child_agent_stream_executor = Some(executor);
        self
    }

    #[doc(hidden)]
    pub fn with_coordinator(mut self, coordinator: impl Into<H::Coordinator>) -> Self {
        self.coordinator = coordinator.into();
        self
    }

    pub fn with_child_session_created_callback(
        mut self,
        callback: AgentToolChildSessionCreatedCallback,
    ) -> Self {
        self.child_session_created = Some(callback);
        self
    }

    async fn spawn_background_child(
        &self,
        prepared: PreparedChildRun<H>,
        cancellation: CancellationToken,
        execution_guard: ChildExecutionGuard<H::Coordinator>,
        mut first: Option<FirstTurn>,
    ) -> anyhow::Result<()> {
        let PreparedChildRun { parent_session_id, mut created, .. } = prepared;
        let child_session_id = created.child_session_id().to_string();
        let coordinator = self.coordinator.clone();
        let single_turn = first.as_ref().is_some_and(|turn| turn.single_turn);
        let mut followups =
            (!single_turn).then(|| coordinator.attach_continuation(&child_session_id));
        let execute_stream = self.child_agent_stream_executor.clone();
        let parent_abort = current_tool_use_context::<H::Context>()
            .and_then(|context| context.abort_token().cloned())
            .unwrap_or_default();
        let tenant = H::tenant();
        let parent = parent_session_id.clone();
        let child = child_session_id.clone();
        let cleanup = created.clone();
        let spawned = std::thread::Builder::new()
            .name("vw-child-agent".to_string())
            .spawn(move || {
                let _execution = execution_guard;
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("failed to build child agent runtime");
                runtime.block_on(H::with_tenant(tenant, async move {
                    let mut needs_permit = false;
                    let mut followup_scope: Option<ChildFollowupScope> = None;
                    loop {
                        let Ok(snapshots) = coordinator.snapshots(&parent, std::slice::from_ref(&child)) else {
                            break;
                        };
                        let Some(task) = snapshots.first() else { break };
                        let turn = task.turn;
                        let Ok(turn_cancellation) = coordinator.turn_cancellation(&child) else {
                            break;
                        };
                        let _ = coordinator.mark_running(&parent, &child);
                        let caller_abort = first.as_ref()
                            .map(|first| first.abandoned.clone())
                            .unwrap_or_default();
                        let execution = async {
                            if needs_permit {
                                tokio::select! {
                                    biased;
                                    _ = turn_cancellation.cancelled() => {
                                        drop(followup_scope.take());
                                        return H::cancel(created.clone(), "child turn cancelled").await;
                                    }
                                    result = coordinator.resume_execution(&child) => result?,
                                }
                            }
                            let run = H::run_controlled(
                                created.clone(), execute_stream.clone(), turn_cancellation.clone(),
                            );
                            match followup_scope.take() {
                                Some(scope) => scope(run).await,
                                None => run.await,
                            }
                        };
                        let execution = {
                            tokio::pin!(execution);
                            tokio::select! {
                                biased;
                                _ = parent_abort.cancelled() => {
                                    turn_cancellation.cancel();
                                    execution.await
                                }
                                _ = caller_abort.cancelled() => {
                                    turn_cancellation.cancel();
                                    execution.await
                                }
                                result = &mut execution => result,
                            }
                        };
                        let closing = cancellation.is_cancelled()
                            || parent_abort.is_cancelled()
                            || caller_abort.is_cancelled();
                        if closing {
                            let _ = coordinator.cancel(&parent, &child);
                        } else {
                            match &execution {
                                Ok(result) if result.terminal_state == ChildAgentTerminalState::Cancelled => {
                                    let _ = coordinator.finish_interrupted_turn(&parent, &child, turn);
                                }
                                Ok(result) if result.terminal_state == ChildAgentTerminalState::Succeeded => {
                                    let _ = coordinator.finish_turn(
                                        &parent, &child, turn, Some(result.output.clone().unwrap_or_default()), None,
                                    );
                                }
                                Ok(result) => {
                                    let error = result.error.clone().unwrap_or_else(|| "child agent execution failed".to_string());
                                    let _ = coordinator.finish_turn(
                                        &parent, &child, turn, None, Some(error),
                                    );
                                }
                                Err(error) => {
                                    let _ = coordinator.finish_turn(
                                        &parent, &child, turn, None, Some(error.to_string()),
                                    );
                                }
                            }
                        }
                        coordinator.pause_execution(&child);
                        let failed = execution.is_err();
                        if let Some(first) = first.take() {
                            let _ = coordinator.cancel_descendants(&child, &[]);
                            if first.result.send(execution).is_err() {
                                let _ = coordinator.cancel(&parent, &child);
                                break;
                            }
                        }
                        if closing || failed {
                            break;
                        }
                        let Some(followups) = followups.as_mut() else { break };
                        let ChildAgentFollowup { prompt, scope } = tokio::select! {
                            biased;
                            _ = cancellation.cancelled() => break,
                            _ = parent_abort.cancelled() => break,
                            next = followups.recv() => match next { Some(next) => next, None => break },
                        };
                        if coordinator.begin_followup(&parent, &child, &prompt).is_err() {
                            break;
                        }
                        if let Err(error) = created.prepare_followup(prompt).await {
                            let _ = coordinator.mark_failed(&parent, &child, error.to_string());
                            break;
                        }
                        followup_scope = scope;
                        needs_permit = true;
                    }
                }));
            });

        if let Err(error) = spawned {
            let message = format!("spawn child agent runtime: {error}");
            let _ = self.coordinator.mark_failed(&parent_session_id, &child_session_id, &message);
            H::cancel(cleanup, "child runtime failed to start").await?;
            anyhow::bail!(message);
        }
        Ok(())
    }

    #[doc(hidden)]
    pub fn available_agents_description(&self) -> String {
        let mut agents = self.agents.iter().collect::<Vec<_>>();
        agents.sort_by_key(|(name, _)| *name);
        if agents.is_empty() {
            return "(not configured)".to_string();
        }

        agents
            .into_iter()
            .map(|(name, config)| {
                let label =
                    config.label.as_deref().map(str::trim).filter(|value| !value.is_empty());
                let description =
                    config.description.as_deref().map(str::trim).filter(|value| !value.is_empty());
                match (label, description) {
                    (Some(label), Some(description)) => {
                        format!("{name} [{label}]: {description}")
                    }
                    (Some(label), None) => format!("{name} [{label}]"),
                    (None, Some(description)) => format!("{name}: {description}"),
                    (None, None) => name.clone(),
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn available_agent_names(&self) -> Vec<String> {
        let mut names = self.agents.keys().cloned().collect::<Vec<_>>();
        names.sort();
        names
    }

    #[doc(hidden)]
    pub fn action_from_args(&self, args: &Value) -> anyhow::Result<AgentToolAction> {
        let explicit = args
            .get("action")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.to_ascii_lowercase());

        match explicit.as_deref() {
            Some("launch" | "spawn") | None => Ok(AgentToolAction::Launch),
            Some("run") => Ok(AgentToolAction::Run),
            Some("status") => Ok(AgentToolAction::Status),
            Some("wait") => Ok(AgentToolAction::Wait),
            Some("send_message") => Ok(AgentToolAction::SendMessage),
            Some("followup_task") => Ok(AgentToolAction::FollowupTask),
            Some("list_agents") => Ok(AgentToolAction::ListAgents),
            Some("stop") => Ok(AgentToolAction::Stop),
            Some(other) => anyhow::bail!(
                "Unknown AgentTool action '{other}'. Supported actions: launch, run, spawn, status, wait, stop, send_message, followup_task, list_agents"
            ),
        }
    }

    fn parent_session_id(&self) -> anyhow::Result<&str> {
        self.parent_session_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| anyhow::anyhow!("AgentTool requires a current parent session ID"))
    }

    fn child_session_ids_from_args(&self, args: &Value) -> anyhow::Result<Vec<String>> {
        let mut ids = Vec::new();
        if let Some(value) = args.get("child_session_id") {
            let Some(value) = value.as_str().map(str::trim).filter(|value| !value.is_empty())
            else {
                anyhow::bail!("'child_session_id' must be a non-empty string");
            };
            ids.push(value.to_string());
        }
        if let Some(values) = args.get("child_session_ids") {
            let Some(values) = values.as_array() else {
                anyhow::bail!("'child_session_ids' must be an array of non-empty strings");
            };
            for value in values {
                let Some(value) = value.as_str().map(str::trim).filter(|value| !value.is_empty())
                else {
                    anyhow::bail!("'child_session_ids' must contain only non-empty strings");
                };
                if !ids.iter().any(|existing| existing == value) {
                    ids.push(value.to_string());
                }
            }
        }
        Ok(ids)
    }

    fn wait_condition_from_args(&self, args: &Value) -> anyhow::Result<WaitCondition> {
        match args
            .get("condition")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("any") => Ok(WaitCondition::Any),
            Some("all") | None => Ok(WaitCondition::All),
            Some(other) => anyhow::bail!("Unknown wait condition '{other}'. Supported: any, all"),
        }
    }

    fn wait_timeout_from_args(&self, args: &Value) -> anyhow::Result<Duration> {
        const DEFAULT_TIMEOUT_MS: u64 = 30_000;
        const MAX_TIMEOUT_MS: u64 = 60_000;
        let timeout_ms = match args.get("timeout_ms") {
            Some(value) => value
                .as_u64()
                .ok_or_else(|| anyhow::anyhow!("'timeout_ms' must be a non-negative integer"))?,
            None => DEFAULT_TIMEOUT_MS,
        };
        Ok(Duration::from_millis(timeout_ms.min(MAX_TIMEOUT_MS)))
    }

    #[doc(hidden)]
    pub fn agent_name_from_args<'a>(&self, args: &'a Value) -> Option<&'a str> {
        args.get("agent")
            .and_then(Value::as_str)
            .or_else(|| args.get("subagent_type").and_then(Value::as_str))
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }

    #[doc(hidden)]
    pub fn prompt_from_args<'a>(&self, args: &'a Value) -> Option<&'a str> {
        args.get("prompt").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty())
    }

    fn turn_from_args<'a>(&self, args: &'a Value) -> anyhow::Result<ChildTurnRequest<'a>> {
        Ok(ChildTurnRequest {
            agent: self
                .agent_name_from_args(args)
                .ok_or_else(|| anyhow::anyhow!("Missing 'agent' parameter"))?,
            prompt: self
                .prompt_from_args(args)
                .ok_or_else(|| anyhow::anyhow!("Missing 'prompt' parameter"))?,
            context: args.get("context").and_then(Value::as_str),
            fork_turns: args
                .get("fork_turns")
                .cloned()
                .map(serde_json::from_value)
                .transpose()?
                .unwrap_or_default(),
        })
    }

    async fn prepare_child_run(
        &self,
        request: ChildTurnRequest<'_>,
        scope: Option<ChildToolScope<'_>>,
    ) -> anyhow::Result<Result<PreparedChildRun<H>, ToolResult>> {
        let agent = request.agent.trim();
        let prompt = request.prompt.trim();
        anyhow::ensure!(!prompt.is_empty(), "Missing 'prompt' parameter");
        let agent_config = match self.agents.get(agent) {
            Some(config) => config,
            None => {
                return Ok(Err(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(format!("Unknown agent '{agent}'")),
                }));
            }
        };
        let max_depth = usize::try_from(agent_config.max_depth).unwrap_or(usize::MAX);
        let parent_session_id = self.parent_session_id()?;
        let task = H::task_summary(prompt);
        if let Some(ancestor) = self.coordinator.matching_ancestor_task(parent_session_id, &task)? {
            return Ok(Err(ToolResult {
                success: false,
                output: String::new(),
                error: Some(format!(
                    "AgentTool refused duplicate delegation: this task matches ancestor session '{}'. Delegate only a distinct, bounded subtask or complete the inherited task directly.",
                    ancestor.child_session_id
                )),
            }));
        }
        let current_depth = H::session_depth(
            self.workspace_dir.to_string_lossy().to_string(),
            parent_session_id.to_string(),
        )
        .await?;
        if current_depth >= max_depth {
            return Ok(Err(ToolResult {
                success: false,
                output: String::new(),
                error: Some(format!(
                    "Agent '{agent}' delegation depth limit reached: current depth {current_depth}, max {max_depth}"
                )),
            }));
        }
        let context = request
            .context
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| vec![json!({"role": "user", "content": value})])
            .unwrap_or_default();
        let parent = current_tool_use_context::<H::Context>();
        let mut allowed_tools = if agent_config.allowed_tools.is_empty()
            && config_agent::builtin_agent_spec(agent)
                .is_some_and(|spec| spec.allow_as_subagent && spec.allowed_tools.is_empty())
        {
            parent.as_ref().map(|ctx| ctx.delegable_tool_ids()).unwrap_or_default()
        } else {
            agent_config.allowed_tools.clone()
        };
        // A primary profile retains its parent capabilities only in a parent session.
        if config_agent::can_delegate_from_agent(agent) {
            allowed_tools.retain(|id| id != "AgentTool");
        }
        let mut input = ChildAgentRunInput {
            parent_session_id: parent_session_id.to_string(),
            directory: self.workspace_dir.to_string_lossy().to_string(),
            agent_key: agent.to_string(),
            model: Self::model_for_child_request(agent_config),
            prompt: prompt.to_string(),
            context,
            allowed_tools,
            default_allowed_skills: agent_config.allowed_skills.clone(),
            trusted_user_selected_skills: parent
                .map(|context| context.trusted_user_selected_skills().iter().cloned().collect())
                .unwrap_or_default(),
        };
        if let Some(scope) = scope {
            let parent = self.controlled_parent()?;
            scope.narrow(&parent, &mut input.allowed_tools);
            anyhow::ensure!(
                !parent.abort_token().is_some_and(CancellationToken::is_cancelled),
                "parent cancelled"
            );
        }
        let created = H::create(input, request.fork_turns).await?;
        Ok(Ok(PreparedChildRun {
            parent_session_id: parent_session_id.to_string(),
            agent: agent.to_string(),
            task,
            created,
        }))
    }

    async fn register_child(
        &self,
        prepared: &PreparedChildRun<H>,
        permit: OwnedSemaphorePermit,
    ) -> anyhow::Result<(CancellationToken, ChildExecutionGuard<H::Coordinator>)> {
        let child = prepared.created.child_session_id();
        let cancellation = match self.coordinator.register(
            &prepared.parent_session_id,
            child,
            &prepared.agent,
            &prepared.task,
        ) {
            Ok(token) => token,
            Err(error) => {
                H::cancel(prepared.created.clone(), "child registration failed").await?;
                return Err(error);
            }
        };
        let guard = ChildExecutionGuard::new(
            self.coordinator.clone(),
            prepared.parent_session_id.clone(),
            child.to_owned(),
            permit,
        );
        if let Some(callback) = &self.child_session_created {
            callback(prepared.event());
        }
        Ok((cancellation, guard))
    }

    async fn handle_launch(&self, args: &Value) -> anyhow::Result<ToolResult> {
        let parallel_permit = match self.capacity()?.try_acquire_owned() {
            Ok(permit) => permit,
            Err(tokio::sync::TryAcquireError::NoPermits) => {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(
                        "AgentTool active subagent limit reached; wait for a running child to finish or cancel it before launching another."
                            .to_string(),
                    ),
                });
            }
            Err(tokio::sync::TryAcquireError::Closed) => {
                anyhow::bail!("AgentTool parallel limiter is unavailable");
            }
        };
        let prepared = match self.prepare_child_run(self.turn_from_args(args)?, None).await? {
            Ok(prepared) => prepared,
            Err(result) => return Ok(result),
        };
        let (cancellation, execution_guard) =
            self.register_child(&prepared, parallel_permit).await?;
        let output = serde_json::to_string(&json!({
            "action": "launch",
            "state": "running",
            "parent_session_id": prepared.parent_session_id,
            "child_session_id": prepared.created.child_session_id(),
            "agent": prepared.agent,
            "task": prepared.task,
        }))?;
        self.spawn_background_child(prepared, cancellation, execution_guard, None).await?;
        Ok(ToolResult { success: true, output, error: None })
    }

    fn controlled_parent(
        &self,
    ) -> anyhow::Result<Arc<tool_context::context::ToolUseContext<H::Context>>> {
        let parent = current_tool_use_context::<H::Context>()
            .ok_or_else(|| anyhow::anyhow!("controlled turn requires a parent context"))?;
        anyhow::ensure!(parent.session() == self.parent_session_id()?, "parent session mismatch");
        anyhow::ensure!(
            parent.agent_name().is_some_and(config_agent::can_delegate_from_agent)
                && parent.tool_is_exposed("AgentTool"),
            "parent cannot delegate"
        );
        Ok(parent)
    }

    /// Start one turn in the authenticated parent's tool context, without a followup mailbox.
    pub async fn start_controlled_turn(
        &self,
        request: ChildTurnRequest<'_>,
        scope: ChildToolScope<'_>,
    ) -> anyhow::Result<RunningChildTurn> {
        let parent = self.controlled_parent()?;
        let config = self
            .agents
            .get(request.agent.trim())
            .ok_or_else(|| anyhow::anyhow!("Unknown agent '{}'", request.agent))?;
        anyhow::ensure!(
            config.enabled && config.allow_as_subagent && !config.hidden,
            "agent unavailable for delegation"
        );
        let abort = parent.abort_token().cloned().unwrap_or_default();
        let permit = tokio::select! {
            biased;
            _ = abort.cancelled() => anyhow::bail!("parent cancelled"),
            permit = self.capacity()?.acquire_owned() => permit?,
        };
        self.start_turn(request, Some(scope), permit)
            .await?
            .map_err(|result| anyhow::anyhow!("{}", result.error.unwrap_or_default()))
    }

    async fn start_turn(
        &self,
        request: ChildTurnRequest<'_>,
        scope: Option<ChildToolScope<'_>>,
        parallel_permit: OwnedSemaphorePermit,
    ) -> anyhow::Result<Result<RunningChildTurn, ToolResult>> {
        let prepared = match self.prepare_child_run(request, scope).await? {
            Ok(prepared) => prepared,
            Err(result) => return Ok(Err(result)),
        };
        let (cancellation, execution_guard) =
            self.register_child(&prepared, parallel_permit).await?;
        let created = prepared.event();
        let (result, receiver) = oneshot::channel();
        let abandoned = CancellationToken::new();
        let guard = abandoned.clone().drop_guard();
        self.spawn_background_child(
            prepared,
            cancellation,
            execution_guard,
            Some(FirstTurn { result, abandoned: abandoned.clone(), single_turn: scope.is_some() }),
        )
        .await?;
        Ok(Ok(RunningChildTurn { created, receiver, cancellation: abandoned, guard }))
    }

    async fn handle_run(&self, args: &Value) -> anyhow::Result<ToolResult> {
        let permit = self
            .capacity()?
            .acquire_owned()
            .await
            .map_err(|_| anyhow::anyhow!("AgentTool parallel limiter is unavailable"))?;
        let running = match self.start_turn(self.turn_from_args(args)?, None, permit).await? {
            Ok(running) => running,
            Err(result) => return Ok(result),
        };
        let AgentToolChildSessionCreated { parent_session_id, agent, task, .. } =
            running.created.clone();
        let result = running.wait().await?;
        let terminal_state = match result.terminal_state {
            ChildAgentTerminalState::Succeeded => "succeeded",
            ChildAgentTerminalState::Failed => "failed",
            ChildAgentTerminalState::Cancelled => "cancelled",
        };
        let output = serde_json::to_string(&json!({
            "action": "run",
            "state": terminal_state,
            "parent_session_id": parent_session_id,
            "child_session_id": result.child_session_id,
            "agent": agent,
            "task": task,
            "terminal_state": terminal_state,
            "output": result.output,
            "error": result.error,
        }))?;
        Ok(ToolResult {
            success: result.terminal_state == ChildAgentTerminalState::Succeeded,
            output,
            error: result.error,
        })
    }

    fn handle_status(&self, args: &Value) -> anyhow::Result<ToolResult> {
        let parent_session_id = self.parent_session_id()?;
        let child_session_ids = self.child_session_ids_from_args(args)?;
        let tasks = self.coordinator.snapshots(parent_session_id, &child_session_ids)?;
        let output = serde_json::to_string(&json!({
            "action": "status",
            "tasks": tasks,
        }))?;
        Ok(ToolResult { success: true, output, error: None })
    }

    async fn handle_wait(&self, args: &Value) -> anyhow::Result<ToolResult> {
        if args.get("condition").and_then(Value::as_str) == Some("activity") {
            return self.handle_activity(args).await;
        }
        let parent_session_id = self.parent_session_id()?;
        let child_session_ids = self.child_session_ids_from_args(args)?;
        let tasks = self.coordinator.snapshots(parent_session_id, &child_session_ids)?;
        if tasks.is_empty() {
            let output = serde_json::to_string(&json!({
                "action": "wait",
                "condition": "all",
                "timed_out": false,
                "tasks": [],
            }))?;
            return Ok(ToolResult { success: true, output, error: None });
        }
        let condition = self.wait_condition_from_args(args)?;
        let outcome = self
            .coordinator
            .wait(
                parent_session_id,
                &child_session_ids,
                condition,
                self.wait_timeout_from_args(args)?,
            )
            .await?;
        let output = serde_json::to_string(&json!({
            "action": "wait",
            "condition": match condition {
                WaitCondition::Any => "any",
                WaitCondition::All => "all",
            },
            "timed_out": outcome.timed_out,
            "tasks": outcome.tasks,
        }))?;
        Ok(ToolResult { success: true, output, error: None })
    }

    fn handle_stop(&self, args: &Value) -> anyhow::Result<ToolResult> {
        let parent_session_id = self.parent_session_id()?;
        let child_session_ids = self.child_session_ids_from_args(args)?;
        if child_session_ids.is_empty() {
            anyhow::bail!("AgentTool stop requires 'child_session_id' or 'child_session_ids'");
        }
        self.coordinator.cancel_descendants(parent_session_id, &child_session_ids)?;
        let tasks = self.coordinator.snapshots(parent_session_id, &child_session_ids)?;
        let output = serde_json::to_string(&json!({
            "action": "stop",
            "tasks": tasks,
        }))?;
        Ok(ToolResult { success: true, output, error: None })
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl<H: AgentHost> Tool for AgentTool<H> {
    fn name(&self) -> &str {
        "AgentTool"
    }

    fn description(&self) -> &str {
        "Delegate a distinct, bounded subtask only when independent work has clear net benefit; handle tightly coupled work directly. Use launch (or spawn) to start independent work in the background and in parallel, run when the result is an immediate dependency, status to inspect tasks, wait for event-driven any/all completion with a bounded timeout, and stop to cancel owned tasks. Use send_message with target/message to queue team data without starting a turn, followup_task with target/message to queue another task for an owned live child runtime, and list_agents to inspect addressable team sessions and turns. wait condition activity observes the current session mailbox, results, cancellation, or timeout. Completed run/wait outputs contain each child's final handoff report, including evidence for research tasks and validation for execution tasks. Continue useful parent work after launch, then verify and synthesize required results before answering."
    }

    fn parameters_schema(&self) -> Value {
        let agent_names = self.available_agent_names();
        json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["launch", "run", "spawn", "status", "wait", "stop", "send_message", "followup_task", "list_agents"],
                    "description": "Operation to perform. Defaults to launch when omitted; launch/spawn starts a background task, while run waits in the foreground."
                },
                "target": {"type":"string","description":"Addressable session ID for send_message or followup_task."},
                "message": {"type":"string","description":"Message body or follow-up task."},
                "agent": {
                    "type": "string",
                    "enum": agent_names,
                    "description": format!("Name of the agent to invoke. Available candidates (name, label, and purpose): {}", self.available_agents_description())
                },
                "subagent_type": {
                    "type": "string",
                    "enum": self.available_agent_names(),
                    "description": "Claude Code-compatible alias for agent; the value must be one of the available agent candidates."
                },
                "prompt": {
                    "type": "string",
                    "description": "A bounded, self-contained task with the expected deliverable, relevant constraints, and validation requirements."
                },
                "fork_turns": {"type":"string","enum":["all","none"],"default":"all","description":"Inherit visible parent history (all) or only environment and permissions (none)."},
                "context": {
                    "type": "string",
                    "description": "Optional task-specific context not already included in prompt."
                },
                "child_session_id": {
                    "type": "string",
                    "description": "A single child session ID for status, wait, or stop."
                },
                "child_session_ids": {
                    "type": "array",
                    "items": {"type": "string"},
                    "description": "Child session IDs for status, wait, or stop. When omitted for status/wait, all tasks of the current parent session are used."
                },
                "condition": {
                    "type": "string",
                    "enum": ["any", "all", "activity"],
                    "description": "any/all wait for child terminal states; activity waits for current-session messages, results, cancellation, or timeout. Defaults to all."
                },
                "timeout_ms": {
                    "type": "integer",
                    "minimum": 0,
                    "maximum": 60000,
                    "description": "Bounded timeout for wait in milliseconds. Defaults to 30000 and is capped at 60000."
                }
            }
        })
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::new(self.name(), self.description(), self.parameters_schema())
            .with_display_name("AgentTool")
            .with_aliases(vec!["Agent".to_string(), "agent_tool".to_string(), "agent".to_string()])
            .with_read_only(false)
            .with_destructive(false)
            .with_concurrency_safe(true)
            .with_requires_user_interaction(false)
            .with_strict(true)
    }

    async fn execute(&self, args: Value) -> anyhow::Result<ToolResult> {
        let action = self.action_from_args(&args)?;
        self.validate_action_fields(&args, action)?;
        if matches!(action, AgentToolAction::Launch | AgentToolAction::Run) {
            let agent = self
                .agent_name_from_args(&args)
                .ok_or_else(|| anyhow::anyhow!("Missing 'agent' parameter"))?;
            self.prompt_from_args(&args)
                .ok_or_else(|| anyhow::anyhow!("Missing 'prompt' parameter"))?;
            if !self.agents.contains_key(agent) {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(format!("Unknown agent '{agent}'")),
                });
            }
        }

        let session = self.parent_session_id.as_deref().unwrap_or_default();
        let paused = matches!(action, AgentToolAction::Run | AgentToolAction::Wait)
            && self.coordinator.pause_execution(session);
        let result = match action {
            AgentToolAction::Launch => self.handle_launch(&args).await,
            AgentToolAction::Run => self.handle_run(&args).await,
            AgentToolAction::Status => self.handle_status(&args),
            AgentToolAction::Wait => self.handle_wait(&args).await,
            AgentToolAction::Stop => self.handle_stop(&args),
            AgentToolAction::SendMessage
            | AgentToolAction::FollowupTask
            | AgentToolAction::ListAgents => self.handle_communication(&args, action).await,
        };
        if paused {
            self.coordinator.resume_execution(session).await?;
        }
        result
    }

    fn render_hint(&self, result: &ToolCallResult) -> Option<ToolRenderHint> {
        let output = result.data.get("output").and_then(Value::as_str)?;
        let body: Value = serde_json::from_str(output).ok()?;
        let details = if body.get("child_session_id").is_some() {
            &body
        } else {
            let tasks = body.get("tasks")?.as_array()?;
            if tasks.len() != 1 {
                return None;
            }
            &tasks[0]
        };
        let metadata = json!({
            "parent_session_id": details.get("parent_session_id")?,
            "child_session_id": details.get("child_session_id")?,
            "agent": details.get("agent")?,
            "task": details.get("task")?,
        });
        Some(ToolRenderHint {
            title: Some("AgentTool".to_string()),
            kind: Some("agent_tool".to_string()),
            summary: details.get("task").and_then(Value::as_str).map(str::to_owned),
            metadata,
        })
    }
}
mod communication;

#[cfg(test)]
mod input_test_support;
#[cfg(test)]
mod spec_input_tests;

#[cfg(test)]
mod communication_input_tests;
