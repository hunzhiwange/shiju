//! A single host-owned child turn. Only notices cross the progress boundary.
use super::{ApiError, CatalogQuery, Error, Grant, HeaderMap, fail, resolve_authority};
use crate::tools::collaboration_acp;
use crate::tools::{AgentTool, ToolUseContext, scope_tool_use_context};
use serde_json::json;
use session_engine::processor_events::StreamEvent;
use session_port::{
    ToolCallStatus, ToolEventKind,
    child_agent::{ChildAgentTerminalState, ForkTurns},
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tool_agents::agent_tool::{ChildToolPolicy, ChildToolScope, ChildTurnRequest};
use tool_context::approval::NonCliApprovalPrompt;
use vw_api_session::CollaborationPhase as Phase;
use vw_api_transport::TenantScope;

pub(crate) enum Notice {
    Created(String),
    Approval { child_id: String, request_id: String },
}

pub(crate) struct Step {
    /// Authenticated parent including its visible message snapshot and run cancellation.
    pub parent: Arc<ToolUseContext>,
    pub agent: String,
    pub phase: Phase,
    pub prompt: String,
    pub expected_model: Option<String>,
    pub allowed_tools: Option<Vec<String>>,
    pub notify: Arc<dyn Fn(Notice) + Send + Sync>,
}

pub(crate) struct Outcome {
    pub child_id: String,
    pub requested_model: String,
    pub terminal: Option<ChildAgentTerminalState>,
    pub error: Option<Error>,
    /// Untrusted handoff for the next step, never a verification verdict.
    pub answer: Option<String>,
    pub trace: Trace,
}

#[derive(Default)]
pub(crate) struct Trace {
    pub acp_source: Option<vw_api_acp_model::acp_model_source::AcpModelSource>,
    pub turns: Vec<Turn>,
    pub calls: BTreeMap<(usize, u32, String), ToolCallStatus>,
    writes: Vec<(usize, u32, String)>,
    error: Option<Error>,
}

pub(crate) struct Turn {
    pub number: u64,
    pub message_id: Option<String>,
    pub models: Vec<(u32, Option<String>)>,
}

impl Trace {
    // The permitted file tools emit no trusted test verdict. Never promote a
    // successful read or a written report to verification success.
    pub fn verification(&self) -> session_engine::collaboration::state::Verdict {
        use session_engine::collaboration::state::Verdict;
        if self.failure().is_some() { Verdict::Failed } else { Verdict::Unknown }
    }

    pub fn artifacts(&self, child: &str) -> Vec<String> {
        self.writes
            .iter()
            .filter(|k| self.calls.get(*k) == Some(&ToolCallStatus::Completed))
            .enumerate()
            .map(|(index, (turn, step, _))| format!("{child}/{turn}/{step}/write-{index}"))
            .collect()
    }

    pub fn denied(&self) -> usize {
        self.calls.values().filter(|s| **s == ToolCallStatus::Denied).count()
    }

    fn failure(&self) -> Option<Error> {
        if let Some(error) = self.error {
            return Some(error);
        }
        if self.denied() > 0 {
            return Some(Error::Denied);
        }
        if self.writes.iter().any(|k| {
            matches!(
                self.calls.get(k),
                None | Some(
                    ToolCallStatus::Running | ToolCallStatus::Waiting | ToolCallStatus::Other(_)
                )
            )
        }) {
            return Some(Error::OwnershipLost);
        }
        if self.calls.values().any(|s| *s != ToolCallStatus::Completed) {
            return Some(Error::ToolFailed);
        }
        None
    }

    fn observe(&mut self, event: &StreamEvent, allowed: &[String]) {
        let index = self.turns.len();
        let Some(turn) = self.turns.last_mut() else {
            self.error = Some(Error::MissingEvidence);
            return;
        };
        let step = turn.models.last().map_or(0, |m| m.0);
        match event {
            StreamEvent::StepStart { step_index, .. } => turn.models.push((*step_index, None)),
            StreamEvent::StepFinish { step_index, model, .. } => {
                if let Some(last) = turn.models.last_mut().filter(|last| last.0 == *step_index) {
                    last.1 = model.clone();
                }
            }
            // The runner can deny an unexposed call without emitting a Tool event.
            StreamEvent::ModelToolCalls(calls) => {
                for call in calls {
                    let status = if allowed.contains(&call.name) {
                        ToolCallStatus::Running
                    } else {
                        ToolCallStatus::Denied
                    };
                    if matches!(call.name.as_str(), "file_write" | "file_edit")
                        && allowed.contains(&call.name)
                    {
                        self.writes.push((index, step, call.id.clone()));
                    }
                    if self.calls.insert((index, step, call.id.clone()), status).is_some() {
                        self.error = Some(Error::ToolFailed);
                    }
                }
            }
            StreamEvent::Tool(tool) if tool.kind == ToolEventKind::Complete => {
                let status = self
                    .calls
                    .entry((index, step, tool.call_id.clone()))
                    .or_insert(ToolCallStatus::Running);
                if matches!(status, ToolCallStatus::Running) {
                    *status = tool.status.clone();
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone)]
pub(crate) struct Observer {
    trace: Arc<Mutex<Trace>>,
    allowed: Vec<String>,
    acp: bool,
    agent: String,
    child: String,
    model: String,
    pub prompts: mpsc::UnboundedSender<NonCliApprovalPrompt>,
}

impl Observer {
    pub fn begin(&self, session: &str, message_id: Option<String>) -> bool {
        if session != self.child {
            return false;
        }
        let Some(number) =
            session_engine::child_agent::coordinator::global_child_agent_coordinator()
                .running_child_turn(session)
        else {
            return false;
        };
        self.trace.lock().unwrap().turns.push(Turn { number, message_id, models: vec![] });
        true
    }

    pub fn bind(&self, options: &mut serde_json::Value) -> bool {
        let mut trace = self.trace.lock().unwrap();
        if options["agent"].as_str() != Some(self.agent.as_str()) {
            trace.error = Some(Error::Denied);
        } else if self.acp {
            match collaboration_acp::bind(options) {
                Ok(source) => trace.acp_source = Some(source),
                Err(error) => trace.error = Some(error),
            }
        } else if session_engine::helpers::is_acp_request(options) {
            trace.error = Some(Error::Denied);
        }
        trace.error.is_none()
    }

    pub fn observe(&self, event: &StreamEvent) -> bool {
        let mut trace = self.trace.lock().unwrap();
        trace.observe(event, &self.allowed);
        if self.acp {
            let failure = match event {
                StreamEvent::StepFinish { finish_reason, model, .. } => {
                    if model.as_ref() != Some(&self.model) {
                        Some(Error::ModelConflict)
                    } else {
                        collaboration_acp::terminal(finish_reason.as_deref()).err()
                    }
                }
                StreamEvent::Done(_)
                    if trace.turns.last().is_none_or(|turn| {
                        turn.models.is_empty() || turn.models.iter().any(|(_, m)| m.is_none())
                    }) =>
                {
                    Some(Error::MissingEvidence)
                }
                StreamEvent::ModelToolCalls(_) | StreamEvent::Tool(_) => Some(Error::Denied),
                StreamEvent::Error(message)
                    if llm_runtime::acp::is_acp_session_changed_message(message) =>
                {
                    Some(Error::OwnershipLost)
                }
                StreamEvent::Error(_) => Some(Error::ToolFailed),
                _ => None,
            };
            if let Some(error) = failure {
                trace.error.get_or_insert(error);
                return false;
            }
        }
        // StepStart precedes the actual provider call.
        if let StreamEvent::StepStart { model, .. } = event
            && model.as_ref() != Some(&self.model)
        {
            trace.error = Some(Error::ModelConflict);
            return false;
        }
        true
    }
}

// Capture only during child creation. The ordinary AgentTool path has no dispatch.
tokio::task_local! {
    static DISPATCH: Dispatch;
    static OBSERVER: Observer;
}

pub(crate) fn observer() -> Option<Observer> {
    OBSERVER.try_with(Clone::clone).ok()
}

#[derive(Clone)]
pub(crate) struct Dispatch {
    acp: bool,
    query: CatalogQuery,
    tenant: TenantScope,
    agent: String,
    model: String,
    trace: Arc<Mutex<Trace>>,
    prompts: mpsc::UnboundedSender<NonCliApprovalPrompt>,
    authority: Arc<serde_json::Value>,
}

impl Dispatch {
    pub fn current() -> Option<Self> {
        DISPATCH.try_with(Clone::clone).ok()
    }

    pub async fn collect(
        &self,
        dir: String,
        body: vw_api_chat::chat::GatewayChatStreamRequest,
        cancel: CancellationToken,
    ) -> Result<session_port::chat_stream::GatewayChatStreamCollected, ApiError> {
        // Capacity waits, approval and hook continuations can outlive a config edit.
        let check = authorize(
            self.tenant.clone(),
            self.query.clone(),
            &self.agent,
            Some(self.model.clone()),
        )
        .await;
        let valid = check.is_ok_and(|(grant, _)| snapshot(&grant) == *self.authority)
            && body.agent.as_deref() == Some(self.agent.as_str())
            && body.model.as_deref() == Some(self.model.as_str())
            && self.query.directory.as_deref() == Some(&dir);
        if !valid || cancel.is_cancelled() {
            let error = if cancel.is_cancelled() { Error::Cancelled } else { Error::Denied };
            self.trace.lock().unwrap().error = Some(error);
            return Err(fail(error));
        }
        if self.acp
            && (body.acp_model_source
                != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
                || !matches!(body.acp_native_selection(), Ok(None))
                || !body.allowed_tools.as_ref().is_some_and(Vec::is_empty))
        {
            self.trace.lock().unwrap().error = Some(Error::Denied);
            return Err(fail(Error::Denied));
        }
        let observer = Observer {
            acp: self.acp,
            agent: self.agent.clone(),
            model: self.model.clone(),
            child: body.session_id.as_ref().ok_or_else(|| fail(Error::MissingContext))?.0.clone(),
            allowed: body.allowed_tools.clone().ok_or_else(|| fail(Error::Denied))?,
            trace: self.trace.clone(),
            prompts: self.prompts.clone(),
        };
        let result = OBSERVER
            .scope(
                observer,
                super::super::stream::collect_controlled_child_chat_stream(
                    dir,
                    body,
                    cancel.clone(),
                ),
            )
            .await;
        if self.acp {
            let mut trace = self.trace.lock().unwrap();
            if cancel.is_cancelled() {
                trace.error = Some(Error::Cancelled);
            } else if result.is_err() || trace.acp_source.is_none() {
                trace.error.get_or_insert(Error::OwnershipLost);
            }
            if let Some(error) = trace.failure() {
                return Err(fail(error));
            }
        }
        result
    }
}

fn snapshot(grant: &Grant) -> serde_json::Value {
    json!([
        grant.project_id,
        grant.parent,
        grant.role,
        grant.parent_model,
        grant.tools,
        grant.rules,
        grant.parallel
    ])
}

async fn authorize(
    tenant: TenantScope,
    query: CatalogQuery,
    key: &str,
    expected: Option<String>,
) -> Result<(Grant, String), ApiError> {
    let (mut rows, grant) =
        resolve_authority(tenant, &HeaderMap::new(), query, Some((key.into(), expected))).await?;
    let row = rows.pop().ok_or_else(|| fail(Error::Denied))?;
    if let Some(error) = row.unavailable_reason {
        return Err(fail(error));
    }
    Ok((
        grant.ok_or_else(|| fail(Error::Denied))?,
        row.effective_model.ok_or_else(|| fail(Error::MissingModel))?,
    ))
}

// Keep ceilings separate. Merging would let a later allow override an earlier
// denial. Path-specific rules are checked by the native tool executor at use.
fn restrict(
    mut context: ToolUseContext,
    rules: &[permission_types::Ruleset],
) -> Result<ToolUseContext, ApiError> {
    use crate::agent::defaults::{DefaultSelection, DefaultsContext, resolve};
    for ceiling in rules.iter().filter(|r| !r.is_empty()) {
        let policy = resolve(
            &Default::default(),
            &DefaultSelection { permission: Some(json!({"*":"allow"})), ..Default::default() },
            &Default::default(),
            &DefaultsContext { permission_ceiling: ceiling.clone(), ..Default::default() },
        )
        .map_err(|_| fail(Error::Denied))?;
        context = context.with_native_permission(Arc::new(policy));
    }
    Ok(context)
}

pub(crate) async fn execute(step: Step) -> Result<Outcome, ApiError> {
    let tenant = crate::session::ui_store::current_tenant_scope();
    if step.parent.tenant_scope() != tenant {
        return Err(fail(Error::Denied));
    }
    let parent = &step.parent;
    let policy = match step.phase {
        Phase::Implement => ChildToolPolicy::NonRecursive,
        // Direct requests have no inferred implementation phase. Keep implicit
        // tool selection read-only, even for roles that inherit write access.
        Phase::Delegate if step.allowed_tools.is_some() => ChildToolPolicy::NonRecursive,
        Phase::Review | Phase::Delegate | Phase::Verify => ChildToolPolicy::ReadOnly,
        _ => return Err(fail(Error::InvalidInput)),
    };
    if step.prompt.trim().is_empty()
        || parent.is_delegated()
        || parent.is_task_reply()
        || !parent.tool_is_exposed("AgentTool")
    {
        return Err(fail(Error::Denied));
    }
    let token = parent.abort_token().ok_or_else(|| fail(Error::MissingContext))?;
    if token.is_cancelled() {
        return Err(fail(Error::Cancelled));
    }
    let dir = parent.workspace_root().ok_or_else(|| fail(Error::MissingProject))?;
    let model = parent.model().ok_or_else(|| fail(Error::MissingModel))?;
    let query = CatalogQuery {
        directory: Some(dir.to_string_lossy().into_owned()),
        session_id: Some(parent.session().into()),
        agent: Some(parent.agent_name().ok_or_else(|| fail(Error::Denied))?.into()),
        model: Some(parent.provider().map_or_else(|| model.into(), |p| format!("{p}/{model}"))),
        allowed_tools: step.allowed_tools,
        disable_tools: false,
    };
    let (grant, model) =
        authorize(tenant.clone(), query.clone(), &step.agent, step.expected_model).await?;
    if query.agent.as_ref() != Some(&grant.parent) {
        return Err(fail(Error::Denied));
    }
    if query.model.as_ref() != Some(&grant.parent_model) {
        return Err(fail(Error::ModelConflict));
    }
    let (prompts, mut approvals) = mpsc::unbounded_channel();
    let trace = Arc::new(Mutex::new(Trace::default()));
    let acp = matches!(grant.role.runtime, config_agent_profile::AgentRuntime::Acp { .. });
    let dispatch = Dispatch {
        acp,
        query,
        tenant,
        agent: step.agent.clone(),
        model: model.clone(),
        trace: trace.clone(),
        prompts,
        authority: Arc::new(snapshot(&grant)),
    };
    let parent_context = restrict(parent.as_ref().clone(), &grant.rules)?;
    if parent_context.native_permission_action("AgentTool", &[], &step.agent)
        == permission_types::Action::Deny
    {
        return Err(fail(Error::Denied));
    }
    let mut rules = grant.rules;
    let parent_count = rules.len();
    rules.push(permission_runtime::next::from_config(&grant.role.permission));
    if let config_agent_profile::AgentDefault::Fixed(value) = &grant.role.defaults.permission {
        rules.push(permission_runtime::next::from_config(value));
    }
    let mut tools = grant.tools.unwrap_or_else(|| {
        if grant.role.allowed_tools.is_empty() {
            parent.delegable_tool_ids()
        } else {
            grant.role.allowed_tools.clone()
        }
    });
    if step.phase == Phase::Delegate {
        // Both the explicit selection and role must name each write tool.
        tools.retain(|id| {
            !matches!(id.as_str(), "file_write" | "file_edit")
                || (grant.role.allowed_tools.contains(id)
                    && dispatch.query.allowed_tools.as_ref().is_some_and(|ids| ids.contains(id)))
        });
    }
    if acp {
        tools.clear();
    }
    for ruleset in &rules {
        let disabled = permission_runtime::next::disabled(&tools, ruleset);
        tools.retain(|id| !disabled.contains(id));
    }
    let role_skills = match &grant.role.defaults.skills {
        config_agent_profile::AgentDefault::Fixed(ids) => ids,
        config_agent_profile::AgentDefault::Inherit => &grant.role.allowed_skills,
    };
    let skills = parent.trusted_user_selected_skills().iter().filter(|id| {
        !acp && role_skills.contains(id)
            && parent.native_permission_action("skill", &[], id) != permission_types::Action::Deny
            && rules.iter().all(|r| {
                permission_runtime::next::evaluate("skill", id, std::slice::from_ref(r)).action
                    != permission_types::Action::Deny
            })
    });
    let context = parent_context
        .with_trusted_user_selected_skills(skills)
        .with_native_mcp_selection(Default::default())
        .with_bypass_non_cli_approval_for_turn(false);
    let notify = step.notify.clone();
    let tool = AgentTool::new(
        std::collections::HashMap::from([(step.agent.clone(), grant.role.clone())]),
        Some(parent.session().into()),
        dir,
    )
    .with_child_session_created_callback(Arc::new(move |event| {
        notify(Notice::Created(event.child_session_id))
    }));
    let running = scope_tool_use_context(Arc::new(context), async {
        if AgentTool::model_for_child_request(&grant.role).as_ref() != Some(&model) {
            return Err(fail(Error::ModelConflict));
        }
        let ctx =
            crate::tools::current_tool_use_context().ok_or_else(|| fail(Error::MissingContext))?;
        tool_context::decision::finalize_tool_input(
            &tool,
            json!({"agent":step.agent,"action":"run","name":step.agent}),
            &ctx,
        )
        .await
        .map_err(|_| fail(if token.is_cancelled() { Error::Cancelled } else { Error::Denied }))?;
        session_engine::child_agent::coordinator::global_child_agent_coordinator()
            .cap_team_capacity(parent.session(), grant.parallel);
        let child_context = restrict(ctx.as_ref().clone(), &rules[parent_count..])?;
        scope_tool_use_context(
            Arc::new(child_context),
            DISPATCH.scope(
                dispatch,
                tool.start_controlled_turn(
                    ChildTurnRequest {
                        agent: &step.agent,
                        prompt: &step.prompt,
                        context: None,
                        fork_turns: if acp { ForkTurns::None } else { ForkTurns::All },
                    },
                    ChildToolScope { policy, tools: Some(&tools) },
                ),
            ),
        )
        .await
        .map_err(|_| fail(if token.is_cancelled() { Error::Cancelled } else { Error::ToolFailed }))
    })
    .await?;
    let child_id = running.child_session_id().to_owned();
    let wait = running.wait();
    tokio::pin!(wait);
    let result = loop {
        tokio::select! {
            result=&mut wait=>break result,
            Some(prompt)=approvals.recv()=>if prompt.reply_target==child_id {
                (step.notify)(Notice::Approval{child_id:child_id.clone(),request_id:prompt.request_id});
            }
        }
    };
    let trace = std::mem::take(&mut *trace.lock().unwrap());
    let terminal = result.as_ref().ok().map(|r| r.terminal_state);
    let answer = result.ok().and_then(|r| r.output);
    let error = match terminal {
        None => Some(Error::OwnershipLost),
        Some(ChildAgentTerminalState::Cancelled) => Some(Error::Cancelled),
        _ if token.is_cancelled() => Some(Error::Cancelled),
        _ if trace.failure().is_some() => trace.failure(),
        Some(ChildAgentTerminalState::Failed) => Some(Error::ToolFailed),
        _ if answer.as_deref().is_none_or(|a| a.trim().is_empty())
            || trace.turns.is_empty()
            || trace.turns.iter().any(|t| {
                t.message_id.is_none()
                    || t.models.is_empty()
                    || t.models.iter().any(|(_, model)| model.is_none())
            }) =>
        {
            Some(Error::MissingEvidence)
        }
        _ => None,
    };
    let answer = answer.filter(|_| !acp || error.is_none());
    Ok(Outcome { child_id, requested_model: model, terminal, error, answer, trace })
}

#[cfg(test)]
#[path = "executor_tests.rs"]
mod tests;

#[path = "planner.rs"]
pub(crate) mod planner;
