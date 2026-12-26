use super::*;
use crate::{AgentSchedulerGateway, host_migration_5_tests::host::TestHost};
use session_port::chat_stream::GatewayChatStreamCollected;
use task_scheduler::runner::gateway_executor::{
    GatewayChatStreamClient, GatewayFuture, TaskWorktreePoolService,
};
use task_scheduler::task_board::detail::TaskReplyExecution;
use tokio::sync::{mpsc, oneshot};
use vw_api_acp_model::acp_model_source::AcpModelSource;
use vw_api_chat::chat::{GatewayChatStreamRequest, SCHEDULER_HANDOFF_OPTION};
use vw_api_chat_identity::ReasoningEffortDto;
use vw_api_transport::{ProjectScope, TenantScope, UserId};

type RequestReceiver = mpsc::UnboundedReceiver<CapturedReply>;

struct CapturedReply {
    body: GatewayChatStreamRequest,
    cancellation: CancellationToken,
    finish: oneshot::Sender<&'static str>,
    local_authorized: bool,
}

tokio::task_local! {
    static LOCAL_AUTHORIZED: bool;
}

static REPLY_CAPTURE: std::sync::LazyLock<
    Mutex<HashMap<String, mpsc::UnboundedSender<CapturedReply>>>,
> = std::sync::LazyLock::new(Default::default);

#[derive(Clone, Debug)]
struct ReplyHost;

impl GatewayExecutorHost for ReplyHost {
    type ContextHost = TestHost;

    fn scope_execution<F: std::future::Future + Send>(
        future: F,
    ) -> impl std::future::Future<Output = F::Output> + Send {
        let authorized = LOCAL_AUTHORIZED.try_with(|authorized| *authorized).unwrap_or(false);
        LOCAL_AUTHORIZED.scope(authorized, future)
    }

    async fn agent_exists(_: &TenantScope, _: &str) -> bool {
        unreachable!()
    }

    async fn execution_agent_matches(_: &TenantScope, _: &str, _: Option<&str>) -> bool {
        unreachable!()
    }

    async fn resolve_task_reply_execution(
        _: &AgentSchedulerContext,
        agent: &str,
        mut options: AgentSchedulerTaskReplyOptions,
    ) -> Result<TaskReplyExecution> {
        let backend = match agent {
            "profile:main" | "profile:review" => {
                anyhow::ensure!(options.acp_model_source.is_none(), "native reply model source");
                None
            }
            "codex" | "profile:acp-codex" => {
                options.acp_model_source.get_or_insert(AcpModelSource::CliLocal);
                Some("codex".into())
            }
            "profile:acp-claude" => Some("claude".into()),
            _ => anyhow::bail!("unknown agent"),
        };
        if options.acp_model_source != Some(AcpModelSource::CliLocal) {
            options.model.get_or_insert_with(|| "connection/default".into());
        }
        Ok(TaskReplyExecution { backend, options })
    }

    fn chat_stream() -> Arc<dyn GatewayChatStreamClient> {
        Arc::new(ReplyStream)
    }

    fn worktree_pool() -> &'static TaskWorktreePoolService {
        unreachable!()
    }

    fn tool_context(
        _: String,
        _: String,
        _: task_scheduler::runner::worktree_owner::SchedulerWorktreeOwner,
    ) -> Arc<tool_context::context::ToolUseContext<TestHost>> {
        unreachable!()
    }
}

#[derive(Debug)]
struct ReplyStream;

impl GatewayChatStreamClient for ReplyStream {
    fn collect_with_observer<'a>(
        &'a self,
        cwd: String,
        body: GatewayChatStreamRequest,
        cancellation: CancellationToken,
        mut observe: GatewayPayloadObserver<'a>,
    ) -> GatewayFuture<'a, GatewayChatStreamCollected> {
        Box::pin(async move {
            let _cancel_on_drop = cancellation.clone().drop_guard();
            if body.agent.as_deref() == Some("acp-codex") {
                observe(&json!({
                    "type": "chat.step_start",
                    "step_index": 0,
                    "created_ms": 1,
                    "model": "runtime/codex",
                }));
            }
            let (finish, finished) = oneshot::channel();
            let sender = REPLY_CAPTURE.lock().unwrap().get(&cwd).unwrap().clone();
            sender
                .send(CapturedReply {
                    body,
                    cancellation: cancellation.clone(),
                    finish,
                    local_authorized: LOCAL_AUTHORIZED.try_with(|authorized| *authorized)
                        .unwrap_or(false),
                })
                .map_err(|_| anyhow::anyhow!("fixture dropped"))?;
            let output = tokio::select! {
                _ = cancellation.cancelled() => anyhow::bail!("cancelled"),
                result = finished => result?,
            };
            Ok(GatewayChatStreamCollected {
                output: output.into(),
                message_id: None,
                parent_message_id: None,
            })
        })
    }
}

async fn next_reply(receiver: &mut RequestReceiver) -> CapturedReply {
    tokio::time::timeout(std::time::Duration::from_secs(5), receiver.recv())
        .await
        .expect("reply dispatch timeout")
        .expect("capture channel")
}

fn comment(id: &str, parent: Option<&str>, delivery: Option<Value>) -> Change {
    serde_json::from_value(json!({
        "op": "comment", "id": id, "reply_to": parent, "body": format!("Discussion {id}"),
        "delivery": delivery,
    }))
    .unwrap()
}

#[tokio::test]
async fn acp_native_16_task_reply_turn_options_dispatches_persisted_choices_and_isolates_turns() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let context = owned_scheduler_context(directory.path())?;
    let cwd = context.project_path().to_str().unwrap().to_owned();
    let project = context.scope().project_scope();
    let other = AgentSchedulerContext::new(
        AgentSchedulerScope::new(ProjectScope::new(
            project.tenant_scope().clone().with_user_id(UserId::new("other-reply-user")?),
            project.project_id().clone(),
        )?),
        directory.path(),
    )?;
    let gateway = StoreBackedAgentSchedulerGateway::<ReplyHost>::default();
    gateway.store.initialize_project(&context)?;
    let template = NewAgentTask {
        id: TaskId::new("reply-options")?,
        title: "Conversation about implementation".into(),
        kind: AgentTaskKind::Finite,
        status: AgentTaskStatus::Draft,
        spec_uri: "spec.md".into(),
        meta_uri: "meta.json".into(),
        assigned_to: None,
        team_id: None,
        room_id: None,
        project_room_id: None,
        delegated_to_team: None,
        schedule: None,
        timezone: None,
        next_scheduled_at: None,
        last_executed_at: None,
        dag: vec![],
        metadata: json!({"model": "old/task-model", "task_board.reply_profile": "main"}),
        created_at_ms: TimestampMs(1),
    };
    let task = gateway.store.create_task(&context, template.clone())?;
    let task_without_default = gateway.store.create_task(
        &context,
        NewAgentTask {
            id: TaskId::new("reply-options-without-default")?,
            metadata: json!({}),
            ..template
        },
    )?;
    let id = task.id.as_str().to_owned();
    let (sender, mut receiver) = mpsc::unbounded_channel();
    REPLY_CAPTURE.lock().unwrap().insert(cwd.clone(), sender);
    let save = |change| gateway.change_task_detail(context.clone(), id.clone(), change);

    let target = gateway.reply_target(context.clone(), id.clone(), None).await?;
    assert_eq!(target.agent.as_deref(), Some("profile:main"));
    assert_eq!(target.session, Session::Missing);
    assert_eq!(
        gateway.reply_target(context.clone(), id.clone(), Some("unknown".into())).await?.session,
        Session::Unavailable,
    );
    assert!(
        save(comment("root", None, None)).await?.collaboration.comments[0].agent_turn.is_none()
    );
    assert!(receiver.try_recv().is_err());

    LOCAL_AUTHORIZED
        .scope(true, save(comment("first", Some("root"), Some(json!({"mode": "start"})))))
        .await?;
    let first = next_reply(&mut receiver).await;
    assert!(first.local_authorized);
    assert_eq!(first.body.model.as_deref(), Some("connection/default"));
    let first_session = first.body.session_id.clone();
    let target =
        gateway.reply_target(context.clone(), id.clone(), Some("profile:main".into())).await?;
    assert_eq!(target.session, Session::Busy);
    assert_eq!(target.active_turn_id.as_deref(), Some("first"));
    assert_eq!(
        gateway.reply_target(other.clone(), id.clone(), None).await?.session,
        Session::Missing
    );
    assert!(
        gateway
            .change_task_detail(other.clone(), id.clone(), Change::StopReply { id: "first".into() })
            .await
            .is_err()
    );
    assert!(!first.cancellation.is_cancelled());

    let queued = comment(
        "queued",
        Some("root"),
        Some(json!({
            "agent": "profile:main", "mode": "queue", "active_turn_id": "first",
            "execution": {"model": "connection/other", "reasoning_effort": "high",
                "tool_ids": ["Read", "Read"], "skill_ids": ["project-skill"], "mcp_tool_ids": []},
        })),
    );
    let queued_detail = save(queued.clone()).await?;
    let queued_turn = queued_detail
        .collaboration
        .comments
        .iter()
        .find(|c| c.id == "queued")
        .unwrap()
        .agent_turn
        .as_ref()
        .unwrap();
    assert_eq!(queued_turn.status, Status::Queued);
    assert_ne!(Some(queued_turn.session_id.as_str()), first_session.as_ref().map(|id| id.as_ref()));
    save(queued.clone()).await?;
    assert!(save(comment("queued", Some("root"), Some(json!({
        "agent": "profile:main", "mode": "queue", "execution": {"model": "connection/different"},
    })))).await.is_err());
    assert!(receiver.try_recv().is_err());

    assert!(
        save(comment(
            "stale",
            Some("root"),
            Some(json!({
                "agent": "profile:main", "mode": "restart", "active_turn_id": "someone-else",
            }))
        ))
        .await
        .is_err()
    );
    assert!(!first.cancellation.is_cancelled());

    first.finish.send("First result").unwrap();
    let second = next_reply(&mut receiver).await;
    assert!(!second.local_authorized);
    assert_eq!(second.body.model.as_deref(), Some("connection/other"));
    assert_eq!(second.body.reasoning_effort, Some(ReasoningEffortDto::High));
    let second_options = second.body.options.as_ref().unwrap();
    assert_eq!(second_options[SCHEDULER_HANDOFF_OPTION]["tool_ids"], json!(["Read"]));
    assert_eq!(second_options[SCHEDULER_HANDOFF_OPTION]["skill_ids"], json!(["project-skill"]));
    assert_eq!(second_options[SCHEDULER_HANDOFF_OPTION]["mcp_tool_ids"], json!([]));
    assert_eq!(second.body.messages.len(), 1);
    let prompt = second.body.messages.last().unwrap()["content"].as_str().unwrap();
    assert!(prompt.contains("Discussion root"));
    assert!(prompt.contains("Discussion queued"));
    assert!(!prompt.contains("First result"));
    assert!(prompt.contains("Write only the user-facing result"));

    let restart = comment(
        "restart",
        Some("root"),
        Some(json!({
            "agent": "profile:main", "mode": "restart", "active_turn_id": "queued",
            "execution": {"model": "connection/other"},
        })),
    );
    LOCAL_AUTHORIZED.scope(true, save(restart.clone())).await?;
    let restarted = next_reply(&mut receiver).await;
    assert!(restarted.local_authorized);
    assert!(second.cancellation.is_cancelled());
    assert_ne!(restarted.body.session_id, second.body.session_id);
    let detail = save(restart).await?;
    for (id, status) in [("first", Status::Completed), ("queued", Status::Stopped)] {
        let turn = detail
            .collaboration
            .comments
            .iter()
            .find(|comment| comment.id == id)
            .and_then(|comment| comment.agent_turn.as_ref())
            .unwrap();
        assert_eq!(turn.status, status);
    }
    assert!(receiver.try_recv().is_err());
    save(Change::StopReply { id: "queued".into() }).await?;
    assert!(!restarted.cancellation.is_cancelled());
    save(Change::StopReply { id: "restart".into() }).await?;
    assert!(restarted.cancellation.is_cancelled());

    let mut previous_acp_session = None;
    let managed = AcpModelSource::SessionModel;
    for (comment_id, agent, source, model) in [
        ("cli", "acp-codex", AcpModelSource::CliLocal, None),
        ("managed", "acp-codex", managed, Some("connection/acp")),
        ("claude-first", "acp-claude", managed, Some("connection/acp")),
        ("claude-second", "acp-claude", managed, Some("connection/acp")),
    ] {
        let request = comment(comment_id, None, Some(json!({
            "agent": format!("profile:{agent}"), "mode": "queue",
            "execution": {"acp_model_source": source, "model": model},
        })));
        let local_authorized = source == AcpModelSource::SessionModel;
        LOCAL_AUTHORIZED.scope(local_authorized, save(request)).await?;
        let acp = next_reply(&mut receiver).await;
        assert_eq!(acp.local_authorized, local_authorized);
        assert_eq!(acp.body.agent.as_deref(), Some(agent));
        assert_eq!(acp.body.acp_model_source, source);
        assert_eq!(acp.body.model.as_deref(), model);
        assert_ne!(acp.body.session_id, previous_acp_session);
        previous_acp_session = acp.body.session_id;
        assert_eq!(acp.body.messages.len(), 1);
        let prompt = acp.body.messages[0]["content"].as_str().unwrap();
        assert!(prompt.contains(&format!("Discussion {comment_id}")));
        assert!(!prompt.contains("ACP response"));
        assert_eq!(acp.body.options.as_ref().unwrap()["full_access"], false);
        acp.finish.send("ACP response").unwrap();
    }

    let restarted_gateway = StoreBackedAgentSchedulerGateway::<ReplyHost> {
        store: gateway.store.clone(),
        ..Default::default()
    };
    let detail = restarted_gateway.task_detail(context.clone(), id.clone()).await?;
    let cli = detail.collaboration.comments.iter().find(|comment| comment.id == "cli").unwrap();
    let turn = cli.agent_turn.as_ref().unwrap();
    assert_eq!(turn.status, Status::Completed);
    assert_eq!(turn.execution.as_ref().unwrap().model.as_deref(), Some("runtime/codex"));
    assert_eq!(turn.agent_binding.as_ref().unwrap().acp_agent.as_deref(), Some("codex"));
    // An old CLI-local reply has no native snapshot. Explicit edits are scoped to this session.
    let session = turn.session_id.clone();
    let resume = |key: &str, level: &str| {
        comment(key, None, Some(json!({
            "agent":"profile:acp-codex", "session_id":session, "mode":"start",
            "execution":{"acp_model_source":"cli_local","acp_native_selection":{
                "backend":"codex","values":[{"address":{"config":"effort"},"value":level}]
            }}
        })))
    };
    let resumed = |change| restarted_gateway.change_task_detail(context.clone(), id.clone(), change);
    for (key, level) in [("high", "high"), ("low", "low"), ("inherit", "low")] {
        let change = if key == "inherit" {
            comment(key, None, Some(json!({
                "agent":"profile:acp-codex", "mode":"start", "session_id":session
            })))
        } else {
            resume(key, level)
        };
        resumed(change.clone()).await?;
        let request = next_reply(&mut receiver).await;
        assert_eq!(request.body.session_id.as_ref().unwrap().0, session);
        assert!(request.body.model.is_none());
        let handoff = &request.body.options.as_ref().unwrap()[SCHEDULER_HANDOFF_OPTION];
        assert_eq!(handoff["acp_native_selection"]["values"][0]["value"], level);
        resumed(change).await?;
        assert!(resumed(resume(key, "different")).await.is_err());
        assert!(resumed(resume("busy", "high")).await.is_err());
        request.finish.send("done").unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let detail = restarted_gateway.task_detail(context.clone(), id.clone()).await.unwrap();
                let turn = detail.collaboration.comments.iter().find(|c| c.id == key)
                    .unwrap().agent_turn.as_ref().unwrap();
                if turn.status == Status::Completed {
                    let selection = turn.execution.as_ref().unwrap().acp_native_selection.as_ref().unwrap();
                    assert_eq!(serde_json::to_value(selection).unwrap()["values"][0]["value"], level);
                    break;
                }
                tokio::task::yield_now().await;
            }
        }).await?;
    }
    assert!(restarted_gateway.change_task_detail(other, id.clone(), resume("foreign", "high")).await.is_err());
    assert!(restarted_gateway.change_task_detail(
        context.clone(), task_without_default.id.as_str().to_owned(), resume("other-task", "high")
    ).await.is_err());
    for invalid in [
        json!({"agent":"profile:acp-codex","mode":"start","session_id":"task-reply-unknown"}),
        json!({"agent":"profile:acp-claude","mode":"start","session_id":session}),
        json!({"agent":"profile:acp-codex","mode":"start","execution":{
            "acp_model_source":"cli_local","acp_native_selection":{
                "backend":"claude","values":[{"address":"model","value":"other"}]
            }
        }}),
    ] {
        assert!(resumed(comment("invalid", None, Some(invalid))).await.is_err());
    }
    resumed(comment("reset", None, Some(json!({
        "session_id":session, "mode":"start", "execution":{"acp_model_source":"cli_local"}
    })))).await?;
    let reset = next_reply(&mut receiver).await;
    let handoff = &reset.body.options.as_ref().unwrap()[SCHEDULER_HANDOFF_OPTION];
    assert_eq!(handoff.get("acp_native_selection"), Some(&Value::Null));
    reset.finish.send("reset").unwrap();
    assert_eq!(gateway.store.load_task(&context, &task.id)?.unwrap().metadata["model"], "old/task-model");
    restarted_gateway.change_task_detail(context.clone(), id.clone(), queued).await?;
    assert!(receiver.try_recv().is_err());
    let no_default_id = task_without_default.id.as_str().to_owned();
    assert!(
        gateway.reply_target(context.clone(), no_default_id.clone(), None).await?.agent.is_none()
    );
    gateway
        .change_task_detail(
            context,
            no_default_id,
            comment(
                "review",
                None,
                Some(json!({
                    "agent": "profile:review", "mode": "start", "execution": {},
                })),
            ),
        )
        .await?;
    let selected = next_reply(&mut receiver).await;
    assert_eq!(selected.body.agent.as_deref(), Some("review"));
    selected.finish.send("Review result").unwrap();

    REPLY_CAPTURE.lock().unwrap().remove(&cwd);
    Ok(())
}
