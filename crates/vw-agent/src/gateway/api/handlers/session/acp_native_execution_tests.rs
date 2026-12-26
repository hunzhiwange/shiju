use super::message_ops::Host;
use crate::agent_scheduler::runner::gateway_executor::{
    FixtureGatewayClient, SchedulerGatewayHost,
};
use crate::gateway::api::handlers::cli_workbench_tests::run_isolated_acp_peer_test;
use anyhow::Result;
use gateway_agent_scheduler::{
    AgentSchedulerGateway, store_gateway::StoreBackedAgentSchedulerGateway,
};
use gateway_session::profile_acceptance_host::ProfileAcceptanceHost;
use serde_json::{Value, json};
use std::{path::Path, sync::Arc, time::Duration};
use task_scheduler::{
    domain::{AgentRunStatus, AgentSchedulerContext, TaskId},
    runner::{
        gateway_executor::{
            GatewayChatStreamClient, GatewayExecutorHost, GatewayLocalAgentExecutor,
            TaskWorktreePoolService,
        },
        local::{LocalAgentRunner, LocalAgentRunnerRequest},
        worktree_owner::SchedulerWorktreeOwner,
    },
    state_machine::AgentTaskStatus,
    store::tasks::NewAgentTask,
    task_board::{AgentTaskBoardService, detail::TaskReplyExecution},
};
use vw_api_acp_model::acp_model_source::AcpModelSource;
use vw_api_agent_scheduler::{
    AgentSchedulerScope, AgentSchedulerTaskAgentTurnStatus, AgentSchedulerTaskReplyOptions,
};
use vw_api_transport::{ProjectScope, TenantScope, common::TimestampMs};

#[test]
fn acp_native_19_catalog_follows_declarations_for_all_backends() {
    use acp_agent_registry::agent_registry::built_in_agent_labels;
    use llm_runtime::acp::native_options::{NativeAccess, project_native_catalog};
    let empty = acp_types::SessionCapabilities {
        session_id: "fixture".into(),
        models: None,
        modes: None,
        config_options: None,
    };
    let declared = acp_types::SessionCapabilities {
        config_options: Some(serde_json::from_value(json!([
            {"id":"engine","name":"Engine","type":"select","category":"model","currentValue":"base",
             "options":[{"value":"base","name":"Base"},{"value":"org/model:high","name":"High"}]},
            {"id":"sandbox","name":"Sandbox","type":"select","category":"model","currentValue":"on",
             "options":[{"value":"on","name":"On"},{"value":"off","name":"Off"}]}
        ])).unwrap()),
        ..empty.clone()
    };
    let legacy = acp_types::SessionCapabilities {
        models: Some(
            serde_json::from_value(json!({"currentModelId":"base","availableModels":[
                {"modelId":"base","name":"Base"},{"modelId":"org/model:high","name":"High"}
            ]}))
            .unwrap(),
        ),
        modes: Some(
            serde_json::from_value(json!({"currentModeId":"low","availableModes":[
                {"id":"low","name":"Low"},{"id":"high","name":"High"}
            ]}))
            .unwrap(),
        ),
        ..empty.clone()
    };
    for backend in built_in_agent_labels().map(|(key, _)| key).chain(["project-fixture"]) {
        let access = if backend == "project-fixture" {
            NativeAccess::Custom
        } else {
            NativeAccess::VerifiedBuiltin
        };
        let project = |info: &acp_types::SessionCapabilities| {
            project_native_catalog(backend, access, AcpModelSource::CliLocal, info).unwrap()
        };
        let choice = serde_json::from_value(selection(backend, "org/model:high")).unwrap();
        assert!(project(&empty).validate_selection(&choice).is_err());
        let fallback = project(&legacy);
        for (address, value, allowed) in [
            ("model", "org/model:high", backend != "employee-acp"),
            ("mode", "high", matches!(backend, "pi" | "openclaw")),
        ] {
            let entry = serde_json::from_value(json!({"backend":backend,
                "values":[{"address":address,"value":value}]}))
            .unwrap();
            assert_eq!(fallback.validate_selection(&entry).is_ok(), allowed, "{backend}/{address}");
        }
        let catalog = project(&declared);
        assert_eq!(
            catalog.validate_selection(&choice).is_ok(),
            backend != "employee-acp",
            "{backend}"
        );
        let restricted = project_native_catalog(
            backend,
            NativeAccess::Restricted,
            AcpModelSource::CliLocal,
            &declared,
        )
        .unwrap();
        assert!(restricted.validate_selection(&choice).is_err());
        assert!(
            project_native_catalog(backend, access, AcpModelSource::SessionModel, &declared)
                .is_err()
        );
        let private = catalog
            .options
            .iter()
            .find(|o| {
                o.address
                    == vw_api_acp_model::native_options::AcpNativeAddress::Config("sandbox".into())
            })
            .unwrap();
        assert!(private.read_only.is_some() && private.current.is_none());
    }
}

fn selection(backend: &str, model: &str) -> Value {
    json!({"backend":backend, "values":[{"address":{"config":"engine"},"value":model}]})
}

macro_rules! isolate {
    ($test:ident) => {
        if run_isolated_acp_peer_test(concat!(module_path!(), "::", stringify!($test))).await {
            return Ok(());
        }
    };
}

async fn install_peer(root: &Path) -> Result<()> {
    let script = root.join("native.py");
    std::fs::write(&script, include_str!("acp_native_execution_peer.py"))?;
    let command = json!({"command":"python3","args":[script],"env":{}});
    agent_config::runtime::update(json!({
        "acp":{"claude":command,"codex":command},
        "agents":{"acp-claude":{"enabled":true,"runtime":{"kind":"acp","backend":"claude"}},
                  "acp-codex":{"enabled":true,"runtime":{"kind":"acp","backend":"codex"}}}
    }))
    .await?;
    Host::invalidate_cache().await;
    Ok(())
}

fn observations(root: &Path) -> Vec<Value> {
    std::fs::read_to_string(root.join("turns"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn acp_native_19_due_cron_rechecks_account_without_fallback() -> Result<()> {
    isolate!(acp_native_19_due_cron_rechecks_account_without_fallback);
    use agent_cron::{Schedule, scheduler::execute_and_persist_job};
    let _lock = Host::env_lock().lock().await;
    let upstream = std::net::TcpListener::bind("127.0.0.1:0")?;
    upstream.set_nonblocking(true)?;
    let _fixture =
        Host::recovery(&format!("http://{}/v1", upstream.local_addr()?), Some("fixture")).await;
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    install_peer(&root).await?;
    let mut config = Host::config().await?;
    config.workspace_dir = root.clone();
    config.config_path = root.join("config.json");
    let patch = serde_json::from_value(json!({
        "job_type":"agent","prompt":"run","acp_agent":"claude","acp_model_source":"cli_local",
        "acp_native_selection":selection("claude","org/model:high"),"project_path":root
    }))?;
    let job = agent_cron::create_job(&config, Schedule::Every { every_ms: 60000 }, patch)?;
    let due = agent_cron::due_jobs(&config, job.next_run)?.remove(0);
    let policy = agent_security::SecurityPolicy::from_config(&config.autonomy, &root);
    let host = crate::cron::scheduler::Host;
    assert!(execute_and_persist_job(&host, &config, &policy, &due, "fixture").await.1);
    let mut saved = agent_cron::get_job(&config, &job.id)?;
    assert_eq!(saved.acp_native_selection, job.acp_native_selection);
    assert!(crate::cron::scheduler::execute_job_now(&config, &saved).await.0);
    saved.fallbacks.push("model-recovery/original".into());
    std::fs::write(root.join("changed"), "")?;
    let (ok, error) = crate::cron::scheduler::execute_job_now(&config, &saved).await;
    assert!(!ok && error.contains("reselect"));
    let cleared = agent_cron::update_job(
        &config,
        &job.id,
        serde_json::from_value(json!({"acp_native_selection":null}))?,
    )?;
    assert!(cleared.acp_native_selection.is_none());
    let (_, request) =
        agent_cron::scheduler::cron_gateway_agent_request(&config, &cleared, "run", None)?;
    assert_eq!(request.acp_native_selection().unwrap(), Some(None));
    assert!(crate::cron::scheduler::execute_job_now(&config, &cleared).await.0);
    assert_eq!(
        observations(&root),
        [
            json!(["org/model:high", "normal"]),
            json!(["org/model:high", "normal"]),
            json!(["base", "low"])
        ]
    );
    assert_eq!(upstream.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
    Ok(())
}

// Use the production scheduler's identity, binding and worktree checks. Only
// this host opts into the loopback fixture instead of the disabled test client.
#[derive(Clone, Debug)]
struct PeerHost;

impl GatewayExecutorHost for PeerHost {
    type ContextHost = <SchedulerGatewayHost as GatewayExecutorHost>::ContextHost;

    async fn agent_exists(tenant: &TenantScope, name: &str) -> bool {
        SchedulerGatewayHost::agent_exists(tenant, name).await
    }

    async fn execution_agent_matches(
        tenant: &TenantScope,
        name: &str,
        backend: Option<&str>,
    ) -> bool {
        SchedulerGatewayHost::execution_agent_matches(tenant, name, backend).await
    }

    async fn resolve_task_reply_execution(
        context: &AgentSchedulerContext,
        agent: &str,
        options: AgentSchedulerTaskReplyOptions,
    ) -> Result<TaskReplyExecution> {
        SchedulerGatewayHost::resolve_task_reply_execution(context, agent, options).await
    }

    fn worktree_pool() -> &'static TaskWorktreePoolService {
        SchedulerGatewayHost::worktree_pool()
    }

    fn chat_stream() -> Arc<dyn GatewayChatStreamClient> {
        Arc::new(FixtureGatewayClient)
    }

    fn tool_context(
        session: String,
        path: String,
        owner: SchedulerWorktreeOwner,
    ) -> Arc<crate::tools::ToolUseContext> {
        SchedulerGatewayHost::tool_context(session, path, owner)
    }
}

fn task(id: &str, metadata: Value) -> Result<NewAgentTask> {
    let mut task = task_scheduler::gateway_executor_contract_tests::finite_task(&TaskId::new(id)?)?;
    task.status = AgentTaskStatus::Draft;
    task.metadata = metadata;
    Ok(task)
}

fn workflow(model: &str) -> vw_api_task::TaskPoolWorkflowSnapshotDto {
    serde_json::from_value(json!({
        "id":"fixture","label":"Fixture","initial_status_key":"human",
        "statuses":[{"key":"human","label":"Human","category":"unstarted"},
            {"key":"agent","label":"Agent","category":"started"},{"key":"done","label":"Done","category":"done"}],
        "steps":[{"status_key":"human","handoff":{"kind":"keep_assignee"}},
            {"status_key":"agent","handoff":{"kind":"agent","agent_id":"acp-claude",
                "instructions":"Review","completion_status_key":"done","return_status_key":"human",
                "execution":{"acp_model_source":"cli_local","acp_native_selection":selection("claude",model)}}},
            {"status_key":"done","handoff":{"kind":"keep_assignee"}}]
    })).unwrap()
}

async fn context(root: &Path) -> Result<AgentSchedulerContext> {
    let tenant = TenantScope::default();
    let (project, _) = crate::project::from_directory(&tenant, root).await?;
    let scope = ProjectScope::new(tenant, project.id.into())?;
    AgentSchedulerContext::new(AgentSchedulerScope::new(scope), root)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn acp_native_19_tasks_and_stage_reentry() -> Result<()> {
    isolate!(acp_native_19_tasks_and_stage_reentry);
    let _lock = Host::env_lock().lock().await;
    let _fixture = Host::recovery("https://example.test/v1", None).await;
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    install_peer(&root).await?;
    let ctx = context(&root).await?;
    tokio::task::spawn_blocking(move || run_tasks(ctx)).await??;
    assert_eq!(
        observations(&root),
        [
            json!(["org/model:high", "normal"]),
            json!(["base", "low"]),
            json!(["org/model:high", "normal"])
        ]
    );
    Ok(())
}

fn run_tasks(ctx: AgentSchedulerContext) -> Result<()> {
    let store = task_scheduler::store::AgentSchedulerStore::new();
    store.initialize_project(&ctx)?;
    store.save_task_board_workflow(&ctx, &workflow("base"))?;
    let executor = GatewayLocalAgentExecutor::<PeerHost>::new(store.clone());
    let runner = LocalAgentRunner::new(&store, &executor);
    let run = |id: &TaskId, now| -> Result<()> {
        let outcome = runner
            .run_once(
                &ctx,
                LocalAgentRunnerRequest { task_id: id.clone(), now_ms: TimestampMs(now) },
            )?
            .unwrap();
        assert_eq!(outcome.run.status, AgentRunStatus::Succeeded);
        Ok(())
    };
    let mut ordinary = task(
        "ordinary",
        json!({"task_board.status_key":"agent","model":"acp://native",
            "agent":"main","acp_agent":"claude","acp_native_selection":selection("claude","org/model:high")}),
    )?;
    ordinary.status = AgentTaskStatus::Queued;
    let id = store.create_task(&ctx, ordinary)?.id;
    run(&id, 1000)?;
    let stage = store.create_task(
        &ctx,
        task("stage", json!({"task_board.status_key":"human","assignee":"login-user"}))?,
    )?;
    let move_to = |key: &str, now| -> Result<()> {
        AgentTaskBoardService::new(&store)
            .move_task(
                &ctx,
                &stage.id,
                vw_api_agent_scheduler::AgentSchedulerMoveTaskPayloadDto {
                    from_status_key: None,
                    to_status_key: key.into(),
                    to_status: None,
                    order_no: None,
                },
                None,
                TimestampMs(now),
            )?
            .unwrap();
        Ok(())
    };
    move_to("agent", 1500)?;
    run(&stage.id, 2000)?;
    move_to("human", 2500)?;
    assert!(
        task_scheduler::task_board::workflow_step_execution(
            &store.load_task(&ctx, &stage.id)?.unwrap()
        )?
        .is_none()
    );
    store.save_task_board_workflow(&ctx, &workflow("org/model:high"))?;
    move_to("agent", 3000)?;
    run(&stage.id, 3500)?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn acp_native_19_reply_reconnect_inherits_then_clears() -> Result<()> {
    isolate!(acp_native_19_reply_reconnect_inherits_then_clears);
    let _lock = Host::env_lock().lock().await;
    let _fixture = Host::recovery("https://example.test/v1", None).await;
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    install_peer(&root).await?;
    let ctx = context(&root).await?;
    let gateway = StoreBackedAgentSchedulerGateway::<PeerHost>::default();
    gateway.store.initialize_project(&ctx)?;
    gateway
        .store
        .create_task(&ctx, task("discussion", json!({"task_board.reply_profile":"acp-claude"}))?)?;
    let mut session = None::<String>;
    for key in ["first", "inherit", "clear"] {
        let mut delivery =
            json!({"agent":"profile:acp-claude","mode":"start","session_id":session});
        if key != "inherit" {
            delivery["execution"] = json!({"acp_model_source":"cli_local"});
            if key == "first" {
                delivery["execution"]["acp_native_selection"] =
                    selection("claude", "org/model:high");
            }
        }
        let change = serde_json::from_value(
            json!({"op":"comment","id":key,"body":"Review","delivery":delivery}),
        )?;
        gateway.change_task_detail(ctx.clone(), "discussion".into(), change).await?;
        let turn = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                let detail = gateway.task_detail(ctx.clone(), "discussion".into()).await.unwrap();
                let turn = detail
                    .collaboration
                    .comments
                    .into_iter()
                    .find(|c| c.id == key)
                    .unwrap()
                    .agent_turn
                    .unwrap();
                if !matches!(
                    turn.status,
                    AgentSchedulerTaskAgentTurnStatus::Queued
                        | AgentSchedulerTaskAgentTurnStatus::Running
                ) {
                    break turn;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await?;
        assert_eq!(turn.status, AgentSchedulerTaskAgentTurnStatus::Completed);
        assert_eq!(turn.execution.unwrap().acp_native_selection.is_some(), key != "clear");
        assert_eq!(session.get_or_insert(turn.session_id.clone()), &turn.session_id);
    }
    assert_eq!(
        observations(&root),
        [
            json!(["org/model:high", "normal"]),
            json!(["org/model:high", "normal"]),
            json!(["base", "low"])
        ]
    );
    Ok(())
}

// The production Codex draft gate must reject a Python command. Exercise the
// positive draft path with a test-only runtime at the external agent boundary.
struct DraftPeer;

#[async_trait::async_trait]
impl gateway_agent_scheduler::TaskCreationDraftRuntime for DraftPeer {
    async fn agent(
        &self,
        _: &AgentSchedulerContext,
        id: &str,
    ) -> Result<gateway_agent_scheduler::TaskCreationDraftAgent, gateway_types::ApiError> {
        assert_eq!(id, "acp-claude");
        Ok(gateway_agent_scheduler::TaskCreationDraftAgent::Acp {
            backend: "claude".into(),
            force_model_selection: false,
            capabilities: vec![
                vw_api_acp_model::acp_model_source::AcpModelSourceCapability::Supported {
                    source: AcpModelSource::CliLocal,
                },
            ],
        })
    }

    fn bundled_plan_skill(&self) -> Result<&'static str, gateway_types::ApiError> {
        unreachable!()
    }

    async fn complete(
        &self,
        ctx: AgentSchedulerContext,
        request: vw_api_chat::chat::GatewayChatStreamRequest,
        cancellation: tokio_util::sync::CancellationToken,
    ) -> Result<String, gateway_types::ApiError> {
        assert_eq!(request.options.as_ref().unwrap()["disable_tools"], true);
        assert_eq!(request.options.as_ref().unwrap()["full_access"], false);
        let result = super::stream::collect_scheduler_gateway_chat_stream(
            ctx.project_path().to_str().unwrap().to_owned(),
            request,
            cancellation,
            |_| {},
        )
        .await?;
        Ok(result.output)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn acp_native_19_draft_respects_read_only_platform_gate() -> Result<()> {
    isolate!(acp_native_19_draft_respects_read_only_platform_gate);
    let _lock = Host::env_lock().lock().await;
    let _fixture = Host::recovery("https://example.test/v1", None).await;
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    install_peer(&root).await?;
    let ctx = context(&root).await?;
    let project = ctx.scope().project_scope().project_id().as_ref();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!(
        "http://{}/v1/agent-scheduler/projects/{project}/tasks/draft",
        listener.local_addr()?
    );
    let runtime: Arc<dyn gateway_agent_scheduler::TaskCreationDraftRuntime> = Arc::new(DraftPeer);
    let gateway = StoreBackedAgentSchedulerGateway::<PeerHost>::default();
    let test_routes = gateway_agent_scheduler::router_with_gateway(Arc::new(gateway))
        .layer(axum::Extension(TenantScope::default()))
        .layer(axum::Extension(runtime));
    let router: axum::Router = axum::Router::new()
        .nest("/v1", crate::gateway::api::handlers::agent_scheduler::router())
        .nest("/fixture", test_routes);
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(25)).build()?;
    let payload = |backend: &str, model: &str| {
        json!({"text":"Draft","agent_id":format!("acp-{backend}"),
        "model_source":"cli_local","acp_native_selection":selection(backend,model)})
    };
    let rejected = http.post(&url).json(&payload("codex", "base")).send().await?;
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        assert_eq!(rejected.status(), reqwest::StatusCode::BAD_GATEWAY);
    } else {
        assert_eq!(rejected.status(), reqwest::StatusCode::BAD_REQUEST);
        assert!(rejected.text().await?.contains("read-only task drafting"));
    }
    assert!(!root.join("turns").exists());
    for model in ["org/model:high", "base"] {
        let response = http
            .post(url.replace("/v1/", "/fixture/"))
            .json(&payload("claude", model))
            .send()
            .await?;
        let draft = response.error_for_status()?.json::<Value>().await?;
        assert_eq!(draft["title"], "Fixture");
        assert!(draft.get("acp_native_selection").is_none());
    }
    server.abort();
    assert_eq!(observations(&root), [json!(["org/model:high", "normal"]), json!(["base", "low"])]);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn acp_native_19_bad_readback_rolls_back_and_empty_catalog_uses_default() -> Result<()> {
    isolate!(acp_native_19_bad_readback_rolls_back_and_empty_catalog_uses_default);
    let _lock = Host::env_lock().lock().await;
    let _fixture = Host::recovery("https://example.test/v1", None).await;
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    install_peer(&root).await?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}", listener.local_addr()?);
    let server = tokio::spawn(async move {
        axum::serve(listener, super::acp_source_tests::native_router()).await.unwrap()
    });
    let http = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(25)).build()?;
    let dir = [("directory", root.to_str().unwrap())];
    let create = async || -> Result<String> {
        let session = http
            .post(format!("{base}/session"))
            .query(&dir)
            .json(&json!({}))
            .send()
            .await?
            .error_for_status()?
            .json::<Value>()
            .await?;
        Ok(session["id"].as_str().unwrap().to_owned())
    };
    let send = async |id: &str, native: Option<Value>| -> Result<String> {
        let mut options = json!({"cwd":root,"full_access":false});
        if let Some(value) = native {
            options["acp_native_selection"] = value;
        }
        let response = http
            .post(format!("{base}/chat/stream"))
            .query(&dir)
            .json(&json!({
                "session_id":id,"agent":"acp-claude","acp_model_source":"cli_local",
                "messages":[{"role":"user","content":"Review"}],"options":options
            }))
            .send()
            .await?;
        Ok(response.text().await?)
    };
    let id = create().await?;
    let mut choice = selection("claude", "org/model:high");
    choice["values"]
        .as_array_mut()
        .unwrap()
        .insert(0, json!({"address":{"config":"effort"},"value":"max"}));
    std::fs::write(root.join("ignore-effort"), "")?;
    assert!(send(&id, Some(choice.clone())).await?.contains("chat.error"));
    assert!(!root.join("turns").exists());
    let controls = std::fs::read_to_string(root.join("controls"))?;
    assert_eq!(
        controls.lines().collect::<Vec<_>>(),
        ["engine org/model:high", "effort max", "engine base"]
    );
    std::fs::remove_file(root.join("ignore-effort"))?;
    assert!(send(&id, Some(choice.clone())).await?.contains("chat.done"));
    std::fs::write(root.join("empty"), "")?;
    let empty = create().await?;
    assert!(send(&empty, Some(choice)).await?.contains("chat.error"));
    assert!(send(&empty, None).await?.contains("chat.done"));
    assert_eq!(observations(&root), [json!(["org/model:high", "max"]), json!(["base", "low"])]);
    server.abort();
    Ok(())
}
