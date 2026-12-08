use super::*;
use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::time::Instant;
use task_scheduler::runner::gateway_request::gateway_local_agent_stream_request;
use task_scheduler::runner::local::{
    ExecutionShutdownUnconfirmed, LocalAgentExecutionRequest, LocalAgentWorkspace,
    execution_metadata_string,
};
use task_scheduler::task_board::detail::{
    PendingTaskReply, TaskReplyExecution, TaskReplyTrace, task_reply_executions, task_reply_responses,
};
use tokio_util::sync::CancellationToken;
use vw_api_task_lifecycle::step_workflow::StepAgentExecutionOptions;
use vw_api_agent_scheduler::{
    AgentSchedulerScope, AgentSchedulerTaskAgentTurnDto as Turn,
    AgentSchedulerTaskAgentTurnStatus as Status, AgentSchedulerTaskCommentDto as Comment,
    AgentSchedulerTaskDetailChange as Change, AgentSchedulerTaskDetailDto as Detail,
    AgentSchedulerTaskReplyExecutionDto as Execution, AgentSchedulerTaskReplyMode as Mode,
    AgentSchedulerTaskReplySession as Session, AgentSchedulerTaskReplyStepDto as Step,
    AgentSchedulerTaskReplyOptions, AgentSchedulerTaskReplyTarget, TASK_REPLY_PROFILE_PREFIX,
};
use vw_api_chat::chat::TASK_REPLY_SESSION_PREFIX;

#[cfg(test)]
#[path = "task_replies_tests.rs"]
mod tests;

type ReplyKey = (AgentSchedulerScope, TaskId, String);
type ReplyExecutionFuture = Pin<Box<dyn Future<Output = (Result<String>, TaskReplyTrace)> + Send>>;

struct QueuedReply {
    id: String,
    cancel: CancellationToken,
    run: ReplyExecutionFuture,
}

#[derive(Clone, Default)]
pub(super) struct ReplyQueues(Arc<Mutex<HashMap<ReplyKey, ReplyQueue>>>);

#[derive(Default)]
struct ReplyQueue {
    active: Option<(String, CancellationToken)>,
    waiting: VecDeque<QueuedReply>,
    shutdown_unconfirmed: bool,
}

impl ReplyQueues {
    pub(super) fn project(
        &self,
        context: &AgentSchedulerContext,
        id: &TaskId,
        detail: &mut Detail,
    ) {
        let queues = self.0.lock().unwrap_or_else(|error| error.into_inner());
        let scope = context.scope().project_scope();
        let author = scope.user_id().as_ref();
        for comment in &mut detail.collaboration.comments {
            let Some(turn) = comment.agent_turn.as_mut() else { continue };
            if !matches!(turn.status, Status::Queued | Status::Running) {
                continue;
            }
            let live = queues.iter().any(|((owner, task_id, agent), queue)| {
                let owner = owner.project_scope();
                task_id == id
                    && agent == &turn.agent
                    && owner.platform_id() == scope.platform_id()
                    && owner.company_id() == scope.company_id()
                    && owner.project_id() == scope.project_id()
                    && owner.user_id().as_ref() == comment.author
                    && (queue.active.as_ref().is_some_and(|(id, _)| id == &comment.id)
                        || queue.waiting.iter().any(|reply| reply.id == comment.id))
            });
            if !live {
                turn.status = Status::Failed;
            }
        }
        if let Some(agent) = detail.reply_agent.as_ref() {
            let key = (context.scope().clone(), id.clone(), agent.clone());
            detail.reply_session =
                if queues.get(&key).is_some_and(|queue| queue.shutdown_unconfirmed) {
                    Session::Unavailable
                } else if let Some(queue) = queues.get(&key) {
                    detail.reply_active_turn_id = queue.active.as_ref().map(|(id, _)| id.clone());
                    Session::Busy
                } else if detail.collaboration.comments.iter().any(|comment| {
                    comment.author == author
                        && comment.agent_turn.as_ref().is_some_and(|turn| {
                            turn.agent == *agent
                                && matches!(turn.status, Status::Completed | Status::Stopped)
                        })
                }) {
                    Session::Idle
                } else {
                    Session::Missing
                };
        }
    }
}

impl<H: GatewayExecutorHost> StoreBackedAgentSchedulerGateway<H> {
    pub(super) async fn resolve_reply_target(
        &self,
        context: &AgentSchedulerContext,
        task_id: &TaskId,
        agent: Option<String>,
    ) -> Result<AgentSchedulerTaskReplyTarget, ApiError> {
        let service = AgentTaskBoardService::new(&self.store);
        let mut detail = service.task_detail(context, task_id)
            .map_err(map_scheduler_error)?
            .ok_or_else(|| ApiError::not_found("task not found"))?;
        detail.reply_agent = agent.or(detail.reply_agent);
        if let Some(agent) = detail.reply_agent.as_deref() {
            validate_target_id(agent)?;
            let task = self.store.load_task(context, task_id)
                .map_err(map_scheduler_error)?
                .ok_or_else(|| ApiError::not_found("task not found"))?;
            if is_archived(&task)
                || H::resolve_task_reply_execution(context, agent, Default::default()).await.is_err()
            {
                detail.reply_session = Session::Unavailable;
            } else {
                self.reply_queues.project(context, task_id, &mut detail);
            }
        }
        Ok(AgentSchedulerTaskReplyTarget {
            agent: detail.reply_agent,
            session: detail.reply_session,
            active_turn_id: detail.reply_active_turn_id,
        })
    }

    // The caller holds the project lock across validation, persistence and queue admission.
    pub(super) async fn save_detail_change(
        &self,
        context: AgentSchedulerContext,
        task_id: TaskId,
        mut change: Change,
    ) -> Result<Detail, ApiError> {
        let author = context.scope().project_scope().user_id().as_ref();
        let service = AgentTaskBoardService::new(&self.store);
        if let Change::StopReply { id } = &change {
            let mut detail = service
                .task_detail(&context, &task_id)
                .map_err(map_scheduler_error)?
                .ok_or_else(|| ApiError::not_found("task not found"))?;
            let turn = detail
                .collaboration
                .comments
                .iter()
                .find(|comment| comment.id == *id && comment.author == author)
                .and_then(|comment| comment.agent_turn.as_ref())
                .ok_or_else(|| ApiError::not_found("agent reply not found"))?;
            let key = (context.scope().clone(), task_id.clone(), turn.agent.clone());
            let queues = self.reply_queues.0.lock().unwrap_or_else(|error| error.into_inner());
            if let Some((_, cancel)) = queues
                .get(&key)
                .and_then(|queue| queue.active.as_ref())
                .filter(|(active, _)| active == id)
            {
                cancel.cancel();
            }
            drop(queues);
            self.reply_queues.project(&context, &task_id, &mut detail);
            return Ok(detail);
        }
        if let Change::EditComment { id, .. } | Change::DeleteComment { id } = &change {
            let mut detail = service
                .task_detail(&context, &task_id)
                .map_err(map_scheduler_error)?
                .ok_or_else(|| ApiError::not_found("task not found"))?;
            self.reply_queues.project(&context, &task_id, &mut detail);
            if detail.collaboration.comments.iter().any(|comment| {
                comment.id == *id
                    && comment
                        .agent_turn
                        .as_ref()
                        .is_some_and(|turn| matches!(turn.status, Status::Queued | Status::Running))
            }) {
                return Err(ApiError::bad_request(
                    "wait for the agent reply before changing this comment",
                ));
            }
        }
        let mut turn = None;
        let mut dispatch = None;
        if let Change::Comment { id, delivery: Some(delivery), .. } = &mut change {
            if let Some(options) = &mut delivery.execution {
                normalize_options(options)?;
            }
            let detail = service
                .task_detail(&context, &task_id)
                .map_err(map_scheduler_error)?
                .ok_or_else(|| ApiError::not_found("task not found"))?;
            if !detail.collaboration.comments.iter().any(|comment| comment.id == *id) {
                let agent = match (delivery.agent.as_str(), delivery.execution.is_some()) {
                    ("", _) => detail.reply_agent.clone()
                        .ok_or_else(|| ApiError::bad_request("the task has no default reply agent"))?,
                    (agent, true) => agent.to_owned(),
                    (agent, false) if detail.reply_agent.as_deref() == Some(agent) => agent.to_owned(),
                    _ => return Err(ApiError::bad_request("the task's reply agent has changed")),
                };
                validate_target_id(&agent)?;
                let task = self.store.load_task(&context, &task_id)
                    .map_err(map_scheduler_error)?
                    .ok_or_else(|| ApiError::not_found("task not found"))?;
                if is_archived(&task) {
                    return Err(ApiError::bad_request("task has been archived"));
                }
                let options = delivery.execution.clone().unwrap_or_default();
                let execution = H::resolve_task_reply_execution(&context, &agent, options)
                    .await
                    .map_err(|_| ApiError::bad_request("agent or reply execution selection is unavailable"))?;
                let executions = task_reply_executions(&task).map_err(map_scheduler_error)?;
                let key = (context.scope().clone(), task_id.clone(), agent.clone());
                let queues = self.reply_queues.0.lock().unwrap_or_else(|error| error.into_inner());
                let queue = queues.get(&key);
                let active_id = queue.and_then(|queue| queue.active.as_ref()).map(|(id, _)| id);
                if (delivery.mode == Mode::Restart && active_id.is_none())
                    || ((delivery.mode == Mode::Restart || delivery.active_turn_id.is_some())
                        && delivery.active_turn_id.as_ref() != active_id)
                {
                    return Err(ApiError::bad_request("the active agent reply has changed"));
                }
                if let Some(queue) = queue {
                    if queue.shutdown_unconfirmed {
                        return Err(ApiError::bad_request(
                            "agent session shutdown could not be confirmed",
                        ));
                    }
                    if delivery.mode == Mode::Start {
                        return Err(ApiError::bad_request("an agent reply is already running"));
                    }
                    if queue.waiting.len() >= 16 {
                        return Err(ApiError::bad_request("the agent reply queue is full"));
                    }
                }
                let session_id = reply_session_id(&detail, author, &agent, &execution, &executions);
                turn = Some(PendingTaskReply {
                    turn: Turn {
                        agent,
                        session_id: session_id.clone(),
                        status: Status::Queued,
                        agent_binding: None,
                        response: String::new(),
                        execution: None,
                    },
                    execution,
                });
                dispatch = Some((key, id.clone(), delivery.mode, session_id));
            }
        }
        let (mut detail, inserted) = service
            .change_task_detail(&context, &task_id, author, change, turn, current_timestamp_ms())
            .map_err(map_task_board_error)?
            .ok_or_else(|| ApiError::not_found("task not found"))?;
        if let Some((key, id, mode, session_id)) = dispatch.filter(|_| inserted) {
            let cancel = CancellationToken::new();
            let request_cancel = cancel.clone();
            let store = self.store.clone();
            let request_context = context.clone();
            let request_task = task_id.clone();
            let request_comment = id.clone();
            // Each reply keeps the authorization of its own submitting request.
            let run = Box::pin(H::scope_execution(async move {
                Self::execute_task_reply(
                    &store,
                    &request_context,
                    &request_task,
                    &request_comment,
                    session_id,
                    &request_cancel,
                )
                .await
            }));
            let reply = QueuedReply { id, cancel, run };
            let mut queues = self.reply_queues.0.lock().unwrap_or_else(|error| error.into_inner());
            let start_worker = !queues.contains_key(&key);
            let queue = queues.entry(key.clone()).or_default();
            if mode == Mode::Restart {
                if let Some((_, cancel)) = &queue.active {
                    cancel.cancel();
                }
                queue.waiting.push_front(reply);
            } else {
                queue.waiting.push_back(reply);
            }
            if start_worker {
                let gateway = self.clone();
                let context = context.clone();
                tokio::spawn(async move { gateway.run_task_replies(context, key).await });
            }
        }
        self.reply_queues.project(&context, &task_id, &mut detail);
        Ok(detail)
    }

    async fn run_task_replies(&self, context: AgentSchedulerContext, key: ReplyKey) {
        let task_id = &key.1;
        let lock = self.project_dispatch_lock(&context);
        let service = AgentTaskBoardService::new(&self.store);
        loop {
            let QueuedReply { id: comment_id, cancel, run } = {
                let _guard = lock.lock().await;
                let mut queues =
                    self.reply_queues.0.lock().unwrap_or_else(|error| error.into_inner());
                let Some(queue) = queues.get_mut(&key) else { return };
                let Some(reply) = queue.waiting.pop_front() else {
                    queues.remove(&key);
                    return;
                };
                queue.active = Some((reply.id.clone(), reply.cancel.clone()));
                reply
            };
            let (result, trace) = match service.update_reply_turn(
                &context,
                task_id,
                &comment_id,
                Status::Running,
                String::new(),
                None,
                current_timestamp_ms(),
            ) {
                Ok(()) => {
                    let (result, trace) = run.await;
                    (result, Some(trace))
                }
                Err(error) => (Err(error), None),
            };
            let unconfirmed = result
                .as_ref()
                .err()
                .is_some_and(|error| error.is::<ExecutionShutdownUnconfirmed>());
            let _guard = lock.lock().await;
            let (status, response) = match result {
                _ if unconfirmed => (Status::Failed, String::new()),
                _ if cancel.is_cancelled() => (Status::Stopped, String::new()),
                Ok(output) if !output.trim().is_empty() => {
                    (Status::Completed, output.trim().chars().take(16_000).collect())
                }
                Ok(_) => (Status::Failed, String::new()),
                Err(_) => (Status::Failed, String::new()),
            };
            if service
                .update_reply_turn(
                    &context,
                    task_id,
                    &comment_id,
                    status,
                    response,
                    trace,
                    current_timestamp_ms(),
                )
                .is_err()
            {
                tracing::warn!("could not persist the result of a task agent reply");
            }
            let mut queues = self.reply_queues.0.lock().unwrap_or_else(|error| error.into_inner());
            if let Some(queue) = queues.get_mut(&key) {
                queue.active = None;
                if unconfirmed {
                    queue.shutdown_unconfirmed = true;
                    queue.waiting.clear();
                    return;
                }
                if queue.waiting.is_empty() {
                    queues.remove(&key);
                    return;
                }
            }
        }
    }

    async fn execute_task_reply(
        store: &AgentSchedulerStore,
        context: &AgentSchedulerContext,
        task_id: &TaskId,
        comment_id: &str,
        session_id: String,
        cancel: &CancellationToken,
    ) -> (Result<String>, TaskReplyTrace) {
        let started_at_ms = current_timestamp_ms();
        let started = Instant::now();
        let mut steps = BTreeMap::<u32, (Option<u64>, Option<u64>)>::new();
        let mut model = None;
        let result =
            Self::collect_task_reply(store, context, task_id, comment_id, cancel, |payload| {
                let Some(index) = payload
                    .get("step_index")
                    .and_then(Value::as_u64)
                    .and_then(|index| u32::try_from(index).ok())
                else {
                    return;
                };
                let kind = payload.get("type").and_then(Value::as_str);
                if model.is_none() && matches!(kind, Some("chat.step_start" | "chat.step_finish")) {
                    model = payload
                        .get("model")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|model| !model.is_empty())
                        .map(str::to_owned);
                }
                match kind {
                    Some("chat.step_start") => {
                        steps.entry(index).or_default().0 =
                            payload.get("created_ms").and_then(Value::as_u64);
                    }
                    Some("chat.step_finish") => {
                        steps.entry(index).or_default().1 =
                            payload.get("finished_ms").and_then(Value::as_u64);
                    }
                    _ => {}
                }
            })
            .await;
        let execution = Execution {
            duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            started_at_ms: Some(started_at_ms),
            model,
            steps: steps
                .into_iter()
                .map(|(index, (start, finish))| Step {
                    index,
                    completed: finish.is_some(),
                    duration_ms: finish.zip(start).and_then(|(end, start)| end.checked_sub(start)),
                })
                .collect(),
        };
        let agent_binding = H::load_execution_agent_identities(context, vec![session_id])
            .await
            .ok()
            .and_then(|identities| identities.into_iter().next().flatten());
        (result, TaskReplyTrace { execution, agent_binding })
    }

    async fn collect_task_reply(
        store: &AgentSchedulerStore,
        context: &AgentSchedulerContext,
        task_id: &TaskId,
        comment_id: &str,
        cancel: &CancellationToken,
        observe_payload: impl FnMut(&Value) + Send,
    ) -> Result<String> {
        let task = store
            .load_task(context, task_id)?
            .ok_or_else(|| anyhow::anyhow!("task not found"))?;
        let detail = AgentTaskBoardService::new(store)
            .task_detail(context, task_id)?
            .ok_or_else(|| anyhow::anyhow!("task not found"))?;
        let comment = detail
            .collaboration
            .comments
            .iter()
            .find(|comment| comment.id == comment_id)
            .ok_or_else(|| anyhow::anyhow!("task comment not found"))?;
        let turn = comment
            .agent_turn
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("task reply turn not found"))?;
        anyhow::ensure!(!is_archived(&task), "task agent reply is no longer available");
        anyhow::ensure!(!cancel.is_cancelled(), "task agent reply was stopped");
        let execution = task_reply_executions(&task)?
            .remove(comment_id)
            .ok_or_else(|| anyhow::anyhow!("task reply execution snapshot is missing"))?;
        let current = H::resolve_task_reply_execution(context, &turn.agent, execution.options.clone()).await?;
        anyhow::ensure!(current == execution, "task reply execution target has changed");
        let tenant = context.scope().project_scope().tenant_scope().clone();
        let profile = turn.agent.strip_prefix(TASK_REPLY_PROFILE_PREFIX);
        let cwd = context
            .project_path()
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("task reply directory must be UTF-8"))?
            .to_owned();
        let task_prompt =
            execution_metadata_string(&task, "prompt").unwrap_or_else(|| task.title.clone());
        let mut prompt = format!(
            "Task {}\n{}\n\nTask description:\n{}\n",
            task_id.as_str(),
            task.title,
            task_prompt
        );
        if let Some(parent) = detail
            .collaboration
            .comments
            .iter()
            .find(|parent| Some(&parent.id) == comment.reply_to.as_ref())
        {
            prompt.push_str("\nReplying to:\n");
            prompt.push_str(&parent.body);
            for link in &parent.attachments {
                prompt.push('\n');
                prompt.push_str(link);
            }
            prompt.push('\n');
        }
        prompt.push_str("\nLatest task reply:\n");
        prompt.push_str(&comment.body);
        for link in &comment.attachments {
            prompt.push('\n');
            prompt.push_str(link);
        }
        prompt.push_str(concat!(
            "\n\nYour final answer will be posted as a reply to this comment. ",
            "Write only the user-facing result. Answer the latest comment directly and keep the reply concise. ",
            "Leave out progress updates, plans, internal reasoning, and tool transcripts.",
        ));
        let request = LocalAgentExecutionRequest {
            project_path: context.project_path().into(),
            scheduler_context: context.clone(),
            task_id: task_id.clone(),
            run_id: RunId::new(comment_id)?,
            title: task.title.clone(),
            prompt,
            model: execution.options.model.clone(),
            agent: profile.map(str::to_owned),
            acp_agent: execution.backend.clone(),
            reasoning_effort: execution.options.reasoning_effort,
            workflow_execution: Some(StepAgentExecutionOptions {
                workflow_enabled: false,
                acp_model_source: execution.options.acp_model_source,
                model: execution.options.model,
                reasoning_effort: execution.options.reasoning_effort,
                tool_ids: execution.options.tool_ids,
                skill_ids: execution.options.skill_ids,
                mcp_tool_ids: execution.options.mcp_tool_ids,
            }),
            workspace: LocalAgentWorkspace { slot_id: None, path: cwd.clone(), branch: None },
        };
        let mut body = gateway_local_agent_stream_request(&request);
        body.session_id = Some(turn.session_id.clone().into());
        let history = previous_replies(&detail, comment, turn, &task_reply_responses(&task));
        if !history.is_empty() {
            drop(body.messages.splice(..0, history));
        }
        if let Some(options) = body.options.as_mut().and_then(Value::as_object_mut) {
            options.remove("acp_force_new_session");
            options.insert("full_access".into(), json!(false));
        }
        // The collector cancels its token on return, including after a successful reply.
        let result = H::chat_stream()
            .collect_scoped(tenant, cwd, body, cancel.child_token(), Box::new(observe_payload))
            .await?;
        Ok(result.output)
    }
}

fn previous_replies(
    detail: &Detail,
    comment: &Comment,
    turn: &Turn,
    responses: &HashMap<&str, &str>,
) -> Vec<Value> {
    let comments = &detail.collaboration.comments;
    let end = comments.iter().position(|prior| prior.id == comment.id).unwrap_or(comments.len());
    let mut replies: Vec<_> = comments[..end]
        .iter().rev().filter_map(|prior| {
            let prior_turn = prior.agent_turn.as_ref()?;
            if prior.deleted || prior.author != comment.author
                || (prior_turn.session_id != turn.session_id
                    && (prior_turn.agent != turn.agent || prior.reply_to != comment.reply_to))
            {
                return None;
            }
            let response = responses.get(prior.id.as_str()).copied()
                .unwrap_or(&prior_turn.response);
            (!response.is_empty()).then_some((prior.body.as_str(), response))
        }).take(3).collect();
    replies.reverse();
    replies.into_iter().flat_map(|(prompt, response)| [
        json!({"role": "user", "content": prompt}),
        json!({"role": "assistant", "content": response.chars().take(4_000).collect::<String>()}),
    ]).collect()
}

fn is_archived(task: &StoredAgentTask) -> bool {
    task.metadata["task_board.archived"].as_bool() == Some(true)
}

fn validate_target_id(agent: &str) -> Result<(), ApiError> {
    let id = agent.strip_prefix(TASK_REPLY_PROFILE_PREFIX).unwrap_or(agent);
    if id.is_empty() || id.len() > 256 || !id.bytes().all(|byte| {
        byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')
    }) {
        return Err(ApiError::bad_request("invalid reply agent ID"));
    }
    Ok(())
}

fn normalize_options(options: &mut AgentSchedulerTaskReplyOptions) -> Result<(), ApiError> {
    if options.model.as_ref().is_some_and(|model| {
        model.len() > 1024 || !model.contains('/')
            || model.split('/').any(|part| part.is_empty() || part.trim() != part)
            || model.chars().any(char::is_control)
    }) {
        return Err(ApiError::bad_request("invalid reply model reference"));
    }
    for ids in [&mut options.tool_ids, &mut options.skill_ids, &mut options.mcp_tool_ids]
        .into_iter().flatten()
    {
        if ids.len() > 256 || ids.iter().any(|id| {
            id.is_empty() || id.len() > 256 || id.trim() != id || id.chars().any(char::is_control)
        }) {
            return Err(ApiError::bad_request("invalid reply resource selection"));
        }
        ids.sort_unstable();
        ids.dedup();
    }
    Ok(())
}

fn reply_session_id(
    detail: &Detail,
    author: &str,
    agent: &str,
    execution: &TaskReplyExecution,
    executions: &BTreeMap<String, TaskReplyExecution>,
) -> String {
    detail.collaboration.comments.iter().rev()
        .filter(|comment| !comment.deleted && comment.author == author)
        .filter_map(|comment| comment.agent_turn.as_ref().map(|turn| (comment, turn)))
        .find(|(_, turn)| turn.agent == agent)
        .filter(|(comment, _)| executions.get(&comment.id).is_some_and(|bound| {
            // CLI-local model selection is owned by the external host and has no pinned ID.
            execution.options.model.is_some()
                && bound.backend == execution.backend
                && bound.options.acp_model_source == execution.options.acp_model_source
                && bound.options.model == execution.options.model
        }))
        .map_or_else(
            || format!("{TASK_REPLY_SESSION_PREFIX}{}", uuid::Uuid::new_v4().simple()),
            |(_, turn)| turn.session_id.clone(),
        )
}
