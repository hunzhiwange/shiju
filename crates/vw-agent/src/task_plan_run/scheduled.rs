//! Runs the shared plan engine with scheduler-owned chat routing and step authority.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use anyhow::{Context, Result, anyhow, bail};
use async_trait::async_trait;
use serde_json::{Value, json};
use session_port::chat_stream::GatewayChatStreamCollected;
use task_plan_runner::{
    SessionRunRequest, SessionRunner,
    runner::{
        DESCENDANT_SHUTDOWN_UNCONFIRMED, run_scheduled_task_plan, wait_for_session_descendants,
    },
};
use task_scheduler::runner::{
    gateway_executor::{GatewayChatStreamClient, GatewayPayloadObserver},
    local::ExecutionShutdownUnconfirmed,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use vw_api_chat::chat::GatewayChatStreamRequest;
use vw_api_task::{TaskPlanRunRequest, TaskPlanRunStreamEventDto};
use vw_api_transport::TenantScope;

use crate::tools::{RunWorktreeOwner, ToolUseContext, scope_tool_use_context};

struct ScheduledPlanRunner<'a> {
    chat: &'a dyn GatewayChatStreamClient,
    tenant: TenantScope,
    route: GatewayChatStreamRequest,
    owner: RunWorktreeOwner,
    observe: Mutex<GatewayPayloadObserver<'a>>,
    cancellation: CancellationToken,
    shutdown_unconfirmed: AtomicBool,
}

impl ScheduledPlanRunner<'_> {
    fn observe(&self, payload: &Value) {
        (self.observe.lock().unwrap_or_else(|error| error.into_inner()))(payload);
    }

    fn observe_plan_event(&self, event: &TaskPlanRunStreamEventDto) {
        if !matches!(event, TaskPlanRunStreamEventDto::SessionDelta { .. }) {
            self.observe(&json!({"type": "task_plan.event", "event": event}));
        }
    }

    async fn collect_turn(
        &self,
        request: SessionRunRequest,
        owner: RunWorktreeOwner,
        orchestration: bool,
        cancellation: CancellationToken,
    ) -> Result<GatewayChatStreamCollected> {
        anyhow::ensure!(!cancellation.is_cancelled(), "workflow execution cancelled");
        let mut body = self.route.clone();
        body.session_id = Some(request.session_id.clone().into());
        body.messages = vec![json!({"role": "user", "content": request.query})];
        body.model = request.model;
        if orchestration {
            let Some(Value::Object(options)) = body.options.as_mut() else {
                bail!("scheduled plan requires scheduler request options");
            };
            task_plan_runner::enable_plan_modes(options);
        }
        let context = Arc::new(
            ToolUseContext::new(&request.session_id, Some(request.root.clone()))
                .with_run_worktree_owner(owner),
        );
        scope_tool_use_context(
            context,
            self.chat.collect_plan_turn_scoped(
                self.tenant.clone(),
                request.root,
                body,
                cancellation,
                Box::new(|payload| self.observe(payload)),
            ),
        )
        .await
    }

    fn turn(&self, session_id: String, root: &str, query: String) -> SessionRunRequest {
        SessionRunRequest {
            session_id,
            query,
            root: root.to_owned(),
            model: self.route.model.clone(),
            agent: self.route.agent.clone(),
            acp_agent: None,
        }
    }
}

#[async_trait]
impl SessionRunner for ScheduledPlanRunner<'_> {
    async fn run_session(
        &self,
        request: SessionRunRequest,
        delta_tx: Option<mpsc::Sender<String>>,
    ) -> Result<String, String> {
        self.run_session_with_cancellation(request, delta_tx, self.cancellation.child_token()).await
    }

    async fn run_session_with_cancellation(
        &self,
        request: SessionRunRequest,
        _delta_tx: Option<mpsc::Sender<String>>,
        cancellation: CancellationToken,
    ) -> Result<String, String> {
        let result = self
            .collect_turn(request, self.owner.clone().without_step_actions(), true, cancellation)
            .await;
        if let Err(error) = &result
            && error.downcast_ref::<ExecutionShutdownUnconfirmed>().is_some()
        {
            self.shutdown_unconfirmed.store(true, Ordering::Release);
            self.cancellation.cancel();
        }
        result.map(|collected| collected.output).map_err(|error| error.to_string())
    }
}

pub(crate) async fn collect_scheduled_plan(
    chat: &dyn GatewayChatStreamClient,
    tenant: TenantScope,
    workspace: String,
    body: GatewayChatStreamRequest,
    cancellation: CancellationToken,
    observe: GatewayPayloadObserver<'_>,
) -> Result<GatewayChatStreamCollected> {
    super::runner::ensure_host();
    let owner = crate::tools::current_tool_use_context()
        .and_then(|context| context.run_worktree_owner().cloned())
        .context("scheduled plan requires the current run's worktree owner")?;
    let session = body.session_id.as_ref().context("scheduled plan requires a session")?.0.clone();
    let query = body
        .messages
        .last()
        .and_then(|message| message["content"].as_str())
        .context("scheduled plan requires a task prompt")?
        .to_owned();
    let request = TaskPlanRunRequest {
        query,
        root: workspace.clone(),
        model: body.model.clone(),
        agent: body.agent.clone(),
        acp_agent: None,
        parent_session_id: Some(session.clone()),
    };
    let runner = ScheduledPlanRunner {
        chat,
        tenant,
        route: body,
        owner,
        observe: Mutex::new(observe),
        cancellation,
        shutdown_unconfirmed: AtomicBool::new(false),
    };

    let mut outcome = None;
    let plan = run_scheduled_task_plan(
        &session,
        &request,
        &runner,
        runner.cancellation.clone(),
        |event| {
            runner.observe_plan_event(&event);
            match event {
                TaskPlanRunStreamEventDto::Finished { status, output, .. }
                    if status == "completed" =>
                {
                    outcome = Some(Ok(output));
                }
                TaskPlanRunStreamEventDto::Blocked { reason, .. } => outcome = Some(Err(reason)),
                _ => {}
            }
            true
        },
    )
    .await;
    if runner.shutdown_unconfirmed.load(Ordering::Acquire) {
        return Err(ExecutionShutdownUnconfirmed(
            "scheduled plan turn shutdown unconfirmed".into(),
        )
        .into());
    }
    plan.map_err(|error| {
        let error = agent_util::credentials::scrub_credentials(&error);
        if error.starts_with(DESCENDANT_SHUTDOWN_UNCONFIRMED) {
            anyhow!(ExecutionShutdownUnconfirmed(error))
        } else {
            anyhow!(error)
        }
    })?;
    anyhow::ensure!(!runner.cancellation.is_cancelled(), "workflow execution cancelled");

    let outcome = outcome.context("scheduled plan ended without an outcome")?;
    let (evidence, actions) = match &outcome {
        Ok(output) => (
            output,
            "交付与验收满足本阶段条件、且本阶段配置了完成动作时，调用 move_workflow_step 执行 complete。若需前一阶段补充输入或返工、且配置了退回动作，调用该工具执行 return。",
        ),
        Err(reason) => (
            reason,
            "计划未通过验收。若需前一阶段补充输入或返工、且配置了退回动作，调用 move_workflow_step 执行 return。禁止执行 complete。",
        ),
    };
    let prompt = format!(
        "【阶段收尾】\n{}\n\n【计划执行结果】\n{evidence}\n\n{actions}\n报告交付结果及实际流转结果后结束本轮。动作失败、无权限或没有配置时，说明实际情况。",
        request.query,
    );
    let moved = Arc::new(AtomicBool::new(false));
    let scoped_owner = runner.owner.clone().for_step_finalization(
        session.clone(),
        outcome.is_err(),
        runner.cancellation.clone(),
        moved.clone(),
    );
    let final_cancellation = runner.cancellation.child_token();
    let final_turn = runner
        .collect_turn(
            runner.turn(session.clone(), &workspace, prompt),
            scoped_owner,
            false,
            final_cancellation.clone(),
        )
        .await;
    wait_for_session_descendants(&session, &session, &final_cancellation, true, |event| {
        runner.observe_plan_event(&event);
        std::future::ready(true)
    })
    .await
    .map_err(ExecutionShutdownUnconfirmed)?;

    if runner.cancellation.is_cancelled() {
        runner.observe_plan_event(&TaskPlanRunStreamEventDto::Cancelled {
            task_id: session.clone(),
            session_id: Some(session),
        });
    }
    let reply = final_turn?;
    anyhow::ensure!(!runner.cancellation.is_cancelled(), "workflow execution cancelled");
    if let Err(reason) = outcome
        && !moved.load(Ordering::Acquire)
    {
        bail!("workflow plan blocked: {}", agent_util::credentials::scrub_credentials(&reason));
    }
    anyhow::ensure!(!reply.output.trim().is_empty(), "workflow finalization returned no reply");
    Ok(reply)
}
