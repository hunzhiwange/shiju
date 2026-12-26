use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use serde_json::json;
use vw_api_transport::common::TimestampMs;

use super::*;
use crate::agent_scheduler::domain::{RunId, TaskId};
use crate::agent_scheduler::store::runs::ClaimTaskRunRequest;
use task_scheduler::gateway_executor_contract_tests::{execution_request, finite_task};

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires python3 for the ACP protocol fixture"]
async fn acp_background_approval_scheduler_writes_only_inside_worktree() -> Result<()> {
    use crate::gateway::api::handlers::session::stream::collect_background_gateway_chat_stream;
    use vw_api_acp_model::acp_model_source::AcpModelSource;

    let _env = crate::test_support::global_async_env_lock().lock().await;
    let _fixture = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        "https://example.test/v1",
        None,
    )
    .await;
    let temp = tempfile::tempdir()?;
    let workspace = temp.path().canonicalize()?.join("worktree");
    std::fs::create_dir(&workspace)?;
    let outside = temp.path().join("outside.txt");
    let peer = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/verify_acp_approval.py");
    crate::config::update(json!({
        "agents":{"acp-codex":{"enabled":true,"runtime":{"kind":"acp","backend":"codex"}}},
        "acp":{"codex":{"command":"python3", "args":[peer, "--peer", workspace, outside]}}
    }))
    .await?;

    let mut task = execution_request(Some("acp-codex"), Some("codex"))?;
    task.workspace.path = workspace.to_string_lossy().into_owned();
    let mut request = gateway_local_agent_stream_request(&task);
    request.acp_model_source = AcpModelSource::CliLocal;
    request.model = None;

    let mut completed = false;
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        collect_background_gateway_chat_stream(task.workspace.path, request, false, |event| {
            completed |= event["type"] == "chat.done";
        }),
    )
    .await??;
    assert!(completed);
    assert!(
        result
            .output
            .contains(r#"ACP_APPROVAL_FIXTURE_DONE [["deny", "deny", "deny"], false, "new"]"#)
    );
    assert_eq!(std::fs::read_to_string(workspace.join("note.txt"))?, "second edit");
    assert!(!outside.exists());
    Ok(())
}

#[test]
fn gateway_executor_workspace_methods_fail_before_pool_io_for_unregistered_project() -> Result<()> {
    task_scheduler::gateway_executor_contract_tests::gateway_executor_workspace_methods_fail_before_pool_io_for_unregistered_project::<SchedulerGatewayHost>()
}

#[test]
fn gateway_executor_execute_collects_stream_output_and_appends_observed_logs() -> Result<()> {
    task_scheduler::gateway_executor_contract_tests::gateway_executor_execute_collects_stream_output_and_appends_observed_logs::<SchedulerGatewayHost>()
}

#[test]
fn gateway_executor_execute_propagates_stream_collection_error() -> Result<()> {
    task_scheduler::gateway_executor_contract_tests::gateway_executor_execute_propagates_stream_collection_error::<SchedulerGatewayHost>()
}

#[tokio::test]
async fn task_execution_logs_use_the_session_binding_from_the_run_project() -> Result<()> {
    use gateway_agent_scheduler::{
        AgentSchedulerGateway, store_gateway::StoreBackedAgentSchedulerGateway,
    };
    use task_scheduler::domain::AgentSchedulerContext;
    use vw_api_agent_scheduler::AgentSchedulerScope;
    use vw_api_transport::{ProjectId, ProjectScope};

    let workspace = tempfile::tempdir()?;
    let tenant = crate::session::ui_store::current_tenant_scope();
    let project = "execution-identity-project";
    let scope = ProjectScope::new(tenant.clone(), ProjectId(project.into()))?;
    let context = AgentSchedulerContext::new(AgentSchedulerScope::new(scope), workspace.path())?;
    let gateway = StoreBackedAgentSchedulerGateway::<SchedulerGatewayHost>::default();
    let task_id = TaskId::new("execution-identity")?;
    let run_id = RunId::new("local-run-execution-identity")?;
    gateway.store.initialize_project(&context)?;
    gateway.store.create_task(&context, finite_task(&task_id)?)?;
    let claimed = gateway.store.claim_task_run(
        &context,
        ClaimTaskRunRequest {
            task_id: task_id.clone(),
            run_id: run_id.clone(),
            lease_acquired_at_ms: TimestampMs(10),
            lease_expires_at_ms: Some(TimestampMs(20)),
        },
    )?;
    assert!(claimed.is_some());
    append_gateway_stream_payload_task_log(
        &gateway.store,
        &context,
        &task_id,
        &run_id,
        TimestampMs(12),
        &json!({"type": "chat.step_start", "step_index": 0, "model": "fixture/shared"}),
    )?;

    let session = gateway_execution_session_id(&task_id, &run_id);
    let definition = config_agent::AgentDefinitionConfig {
        label: Some("Review agent".into()),
        runtime: config_agent_profile::AgentRuntime::Acp { backend: "codex".into() },
        ..Default::default()
    };
    let binding =
        crate::session::agent_binding::AgentBinding::from_definition("review".into(), &definition);
    let home = crate::global::paths().home.clone();
    let save = session_engine::binding_store::save_scoped;
    save(home.clone(), tenant.clone(), "another-project", &session, &binding).await?;
    let logs =
        gateway.task_logs(context.clone(), task_id.as_str().into()).await.expect("task logs");
    assert!(logs.executions[0].agent_binding.is_none());

    save(home, tenant, project, &session, &binding).await?;
    let logs = gateway.task_logs(context, task_id.as_str().into()).await.expect("task logs");
    assert_eq!(logs.executions[0].agent_binding.as_ref(), Some(&binding.identity()));
    assert_eq!(logs.executions[0].model.as_deref(), Some("fixture/shared"));
    Ok(())
}

#[test]
fn gateway_real_chat_client_is_disabled_in_unit_tests() -> Result<()> {
    let chat = RealGatewayChatStreamClient;
    let chat_error = run_gateway_future("real chat stub", async move {
        chat.collect_with_observer(
            "/repo".to_string(),
            gateway_local_agent_stream_request(&execution_request(None, None)?),
            tokio_util::sync::CancellationToken::new(),
            Box::new(|_| {}),
        )
        .await
    })
    .expect_err("real chat stream is disabled");
    assert!(chat_error.to_string().contains("disabled in tests"));
    Ok(())
}

#[tokio::test]
async fn task_pool_background_run_preserves_loopback_subscription_authorization() {
    use axum::{
        Router,
        body::{Body, to_bytes},
        extract::ConnectInfo,
        http::{Request, header},
        middleware::from_fn,
        routing::get,
    };
    use std::net::SocketAddr;
    use task_scheduler::runner::gateway_executor::GatewayExecutorHost;
    use tower::ServiceExt;

    let app = Router::new()
        .route(
            "/",
            get(|| async {
                tokio::spawn(SchedulerGatewayHost::scope_execution(async {
                    tokio::task::spawn_blocking(SchedulerGatewayHost::scope_blocking_execution(
                        || {
                            run_gateway_future(
                                "task pool authorization probe",
                                SchedulerGatewayHost::scope_execution(async {
                                    Ok(chatgpt::local_enabled_for_test())
                                }),
                            )
                        },
                    ))
                    .await
                    .unwrap()
                    .unwrap()
                }))
                .await
                .unwrap()
                .to_string()
            }),
        )
        .layer(from_fn(chatgpt::local_gateway));

    for (forwarded, expected) in [(false, "true"), (true, "false")] {
        let mut request = Request::builder()
            .uri("/")
            .header(header::HOST, "127.0.0.1")
            .extension(ConnectInfo("127.0.0.1:12345".parse::<SocketAddr>().unwrap()));
        if forwarded {
            request = request.header(header::FORWARDED, "for=192.0.2.1");
        }
        let response = app.clone().oneshot(request.body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let body = to_bytes(response.into_body(), 16).await.unwrap();
        assert_eq!(&body[..], expected.as_bytes());
    }
}

#[test]
fn task_pool_recovery_gateway_passes_stop_to_stream() -> Result<()> {
    task_scheduler::gateway_executor_contract_tests::task_pool_recovery_gateway_passes_stop_to_stream::<SchedulerGatewayHost>()
}

async fn exercise_task_pool_worktree(git: bool, fail_run: bool) -> Result<()> {
    use crate::tools::{Tool, ToolUseContext, scope_tool_use_context};
    let _env_lock =
        crate::test_support::global_env_lock().lock().unwrap_or_else(|error| error.into_inner());
    let dir = tempfile::tempdir()?;
    if git {
        let repo = git2::Repository::init(dir.path())?;
        std::fs::write(dir.path().join("seed.txt"), "seed")?;
        let mut index = repo.index()?;
        index.add_path(Path::new("seed.txt"))?;
        index.write()?;
        let tree = repo.find_tree(index.write_tree()?)?;
        let signature = git2::Signature::now("Test", "test@example.com")?;
        repo.commit(Some("HEAD"), &signature, &signature, "seed", &tree, &[])?;
    }
    let store = AgentSchedulerStore::new();
    store.initialize_project(dir.path())?;
    let task_id = TaskId::new("explicit-worktree-task")?;
    let run_id = RunId::new("explicit-worktree-run")?;
    store.create_task(dir.path(), finite_task(&task_id)?)?;
    store
        .claim_task_run(
            dir.path(),
            ClaimTaskRunRequest {
                task_id: task_id.clone(),
                run_id: run_id.clone(),
                lease_acquired_at_ms: TimestampMs(100),
                lease_expires_at_ms: None,
            },
        )?
        .expect("claim");
    store
        .heartbeat_run(dir.path(), &run_id, TimestampMs(101), TimestampMs(10_000))?
        .expect("running heartbeat");
    let path = dir.path().to_path_buf();
    let owned_path = path.clone();
    let owned_store = store.clone();
    let owned_task = task_id.clone();
    let owned_run = run_id.clone();
    crate::project::instance::provide(&path, None, move || {
        Box::pin(async move {
            let context = Arc::new(
                ToolUseContext::new(
                    "explicit-worktree-run",
                    Some(owned_path.to_string_lossy().into_owned()),
                )
                .with_run_worktree_owner(crate::tools::RunWorktreeOwner::new(
                    crate::tools::context::run_worktree::SchedulerWorktreeOwner {
                        context: task_scheduler::domain::AgentSchedulerContext::new(
                            task_scheduler::store::AgentSchedulerStorageContext::storage_scope(
                                owned_path.as_path(),
                            )?,
                            owned_path.clone(),
                        )?,
                        agent_exists: |_, _| Ok(true),
                        claims: Default::default(),
                        store: owned_store.clone(),
                        project_path: owned_path.clone(),
                        task_id: owned_task.clone(),
                        run_id: owned_run.clone(),
                    },
                )),
            );
            assert!(context.worktree_binding_state().directory.is_none());
            assert!(owned_store.list_task_artifacts(&owned_path, &owned_task)?.is_empty());
            if git {
                assert_eq!(git2::Repository::open(&owned_path)?.worktrees()?.len(), 0);
            }
            let result = scope_tool_use_context(
                context.clone(),
                crate::tools::enter_worktree::EnterWorktreeTool::new()
                    .call(json!({"name": "explicit-task"})),
            )
            .await;
            if !git {
                assert!(result.is_err());
                assert!(context.worktree_binding_state().directory.is_none());
                assert!(owned_store.list_task_artifacts(&owned_path, &owned_task)?.is_empty());
                assert!(!owned_path.join(".git").exists());
                return Ok::<_, anyhow::Error>(());
            }
            result?;
            let binding = context.worktree_binding_state();
            let workspace = context.workspace_root().expect("effective directory");
            assert_ne!(workspace, owned_path);
            std::fs::write(workspace.join("draft.txt"), "recoverable")?;
            assert!(!owned_path.join("draft.txt").exists());
            let output = std::process::Command::new("git")
                .args(["rev-parse", "--show-toplevel"])
                .current_dir(&workspace)
                .output()?;
            assert!(output.status.success());
            assert_eq!(
                Path::new(String::from_utf8(output.stdout)?.trim()).canonicalize()?,
                workspace.canonicalize()?
            );
            let artifacts = owned_store.list_task_artifacts(&owned_path, &owned_task)?;
            assert_eq!(artifacts.len(), 1);
            assert_eq!(artifacts[0].run_id.as_ref(), Some(&owned_run));
            assert_eq!(artifacts[0].path, binding.directory);
            assert_eq!(artifacts[0].payload["binding"]["branch"], binding.branch.unwrap());
            if fail_run {
                owned_store
                    .finish_run(
                        &owned_path,
                        &owned_run,
                        crate::agent_scheduler::store::runs::AgentRunFinishStatus::Failed,
                        TimestampMs(200),
                        Some("model failed".into()),
                    )?
                    .expect("finished run");
                context.run_worktree_owner().unwrap().release_directories()?;

                assert_eq!(std::fs::read_to_string(workspace.join("draft.txt"))?, "recoverable");
                assert!(git2::Repository::open(&workspace).is_ok());
            } else {
                let exit = scope_tool_use_context(
                    context.clone(),
                    crate::tools::exit_worktree::ExitWorktreeTool::new().call(json!({})),
                )
                .await?;
                assert_eq!(exit.data["dirty"], true);
                assert!(workspace.exists());
                assert!(
                    scope_tool_use_context(
                        context.clone(),
                        crate::tools::exit_worktree::ExitWorktreeTool::new()
                            .call(json!({"force": true}))
                    )
                    .await
                    .is_err()
                );
                std::fs::remove_file(workspace.join("draft.txt"))?;
                let error = scope_tool_use_context(
                    context.clone(),
                    crate::tools::ExitWorktreeTool::new().call(json!({})),
                )
                .await
                .expect_err("managed deletion requires existing preflight and snapshot API");
                assert!(error.to_string().contains("deletion-preflight"));
                assert!(workspace.exists());
                assert!(context.worktree_binding_state().directory.is_some());
            }
            context.run_worktree_owner().unwrap().release_directories()?;
            Ok(())
        })
    })
    .await??;
    Ok(())
}

#[tokio::test]
async fn task_pool_worktree_created_only_by_explicit_tool() -> Result<()> {
    exercise_task_pool_worktree(true, false).await
}

#[tokio::test]
async fn task_pool_worktree_non_git_rejected_without_side_effects() -> Result<()> {
    exercise_task_pool_worktree(false, false).await
}

#[tokio::test]
async fn task_pool_worktree_failed_run_preserves_changes() -> Result<()> {
    exercise_task_pool_worktree(true, true).await
}

#[test]
fn task_board_handoff_e2e_handoff_llm_request_preserves_named_cli_profile() -> Result<()> {
    use vw_api_acp_model::acp_model_source::AcpModelSource;
    let mut request = execution_request(Some("reviewer"), Some("codex"))?;
    request.model = None;
    request.workflow_execution = Some(serde_json::from_value(json!({
        "acp_model_source": "cli_local"
    }))?);
    let body = gateway_local_agent_stream_request(&request);
    assert_eq!(body.agent.as_deref(), Some("reviewer"));
    assert_eq!(body.acp_model_source, AcpModelSource::CliLocal);
    assert_eq!(body.options.unwrap()["acp_non_interactive_permissions"], "deny");
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn task_board_handoff_e2e_handoff_llm_request_native_validates_capabilities_before_model_io()
-> Result<()> {
    exercise_native_handoff_capability_validation(false).await
}

#[tokio::test(flavor = "multi_thread")]
async fn task_board_handoff_e2e_handoff_plan_run_gateway_reuses_handoff_capability_validation()
-> Result<()> {
    exercise_native_handoff_capability_validation(true).await
}

async fn exercise_native_handoff_capability_validation(plan_turn: bool) -> Result<()> {
    use crate::gateway::api::handlers::session::stream::Host;
    use gateway_session::stream_runtime_acceptance_host::RuntimeAcceptanceHost;

    let _env = Host::env_lock().lock().await;
    let _fixture = Host::recovery("https://example.test/v1", None).await;
    let _streams = Host::stream_guard().await;
    let temp = tempfile::tempdir()?;
    let path = temp.path().canonicalize()?;
    let directory = path.to_string_lossy().into_owned();
    let skill_path = path.join("skills/review/SKILL.md");
    std::fs::create_dir_all(skill_path.parent().unwrap())?;
    std::fs::write(
        skill_path,
        "---\nname: review\ndescription: Review fixture\n---\nCAPTURED_REVIEW_SKILL\n",
    )?;
    let fixture = path.join("mcp.py");
    std::fs::write(&fixture, include_str!("../../session/native_defaults_mcp_fixture.py"))?;
    std::fs::write(
        path.join(".vwacprc.json"),
        serde_json::to_vec(&json!({
            "mcpServers": [
                {"name":"selected", "command":"python3", "args":[fixture]},
                {"name":"excluded_server", "command":"python3", "args":[fixture]}
            ]
        }))?,
    )?;
    Host::update_config(json!({
        "agents": {"main": {
            "defaults":{
                "full_access":false,
                "mcp":{"mode":"fixed","value":["selected"]},
                "permission":{"mode":"fixed","value":{"*":"allow","file_write":"deny"}}
            },
            "permission":{"move_workflow_step":"allow", "file_read":"allow", "skill":"allow"}
        }}
    }))
    .await?;

    let selected = tool_mcp::mcp_tool::mcp_tool_id("selected", "Echo Tool")?;
    let other = tool_mcp::mcp_tool::mcp_tool_id("excluded_server", "Echo Tool")?;
    for (index, selection, error) in [
        (
            0,
            json!({"tool_ids":["file_read","skill"],"skill_ids":["review"],
                  "mcp_tool_ids":[selected]}),
            None,
        ),
        (1, json!({"tool_ids":[],"skill_ids":[],"mcp_tool_ids":[]}), None),
        (2, json!({"mcp_tool_ids":[other]}), Some("selection is unavailable")),
        (3, json!({"skill_ids":["removed-skill"]}), Some("skill selection")),
        (4, json!({"tool_ids":["file_write"]}), Some("selection is unavailable")),
        (5, json!({}), Some("未找到模型")),
        (
            6,
            json!({"workflow_enabled":true,"tool_ids":["file_read","skill"],
                  "skill_ids":["review"],"mcp_tool_ids":[selected]}),
            None,
        ),
        (
            7,
            json!({"workflow_enabled":true,"tool_ids":["file_write"]}),
            Some("selection is unavailable"),
        ),
    ] {
        if (index >= 6) != plan_turn {
            continue;
        }
        let with_selection = matches!(index, 0 | 6);
        let mut request = execution_request(Some("main"), None)?;
        request.run_id = RunId::new(format!("handoff-run-{index}"))?;
        request.project_path = path.clone();
        request.workspace.path.clone_from(&directory);
        request.model = Some(
            if index == 5 { "model-recovery/missing" } else { "model-recovery/original" }.into(),
        );
        request.prompt = "Work instructions occur once; do not use @{tool:unavailable}.".into();
        request.workflow_execution = Some(serde_json::from_value(selection)?);
        let mut body = gateway_local_agent_stream_request(&request);
        if plan_turn {
            task_plan_runner::enable_plan_modes(
                body.options.as_mut().unwrap().as_object_mut().unwrap(),
            );
        }
        let session = body.session_id.as_ref().unwrap().0.clone();
        let owner = task_scheduler::runner::worktree_owner::SchedulerWorktreeOwner {
            store: AgentSchedulerStore::new(),
            project_path: path.clone(),
            context: request.scheduler_context,
            task_id: request.task_id,
            run_id: request.run_id,
            claims: Default::default(),
            agent_exists: |_, _| Ok(true),
        };
        let mut owner = crate::tools::RunWorktreeOwner::new(owner);
        if plan_turn {
            owner = owner.without_step_actions();
        }
        let context = Arc::new(
            crate::tools::ToolUseContext::new(&session, Some(directory.clone()))
                .with_run_worktree_owner(owner),
        );
        if error.is_none() {
            Host::enqueue(vec![
                llm_runtime::StreamEvent::Delta("done".into()),
                llm_runtime::StreamEvent::Done {
                    usage: Default::default(),
                    finish_reason: Some("stop".into()),
                },
            ]);
        }
        let result = crate::tools::scope_tool_use_context(
            context,
            collect_gateway_turn(
                directory.clone(),
                body,
                tokio_util::sync::CancellationToken::new(),
                plan_turn,
                Box::new(|_| {}),
            ),
        )
        .await;
        let captured = Host::captured(&session);
        if let Some(error) = error {
            let actual = result.expect_err("invalid selection must fail").to_string();
            assert!(actual.contains(error), "{actual}");
            assert!(captured.is_empty());
            continue;
        }
        assert_eq!(result?.output, "done");
        assert_eq!(captured.len(), 1);
        let captured = &captured[0];
        assert_eq!(captured.model.as_deref(), Some("model-recovery/original"));
        let messages = serde_json::to_string(&captured.messages)?;
        assert_eq!(messages.matches("Work instructions occur once").count(), 1);
        assert_eq!(messages.matches("CAPTURED_REVIEW_SKILL").count(), usize::from(with_selection));
        assert_eq!(
            captured.tool_specs.iter().any(|tool| tool.id == "move_workflow_step"),
            !plan_turn
        );
        assert_eq!(captured.tool_specs.iter().any(|tool| tool.id == "file_read"), with_selection);
        let mcp = captured.tool_specs.iter().find(|tool| tool.id == "tool_search");
        assert_eq!(mcp.is_some(), with_selection);
        if let Some(mcp) = mcp {
            assert!(
                mcp.description.contains("selected")
                    && !mcp.description.contains("excluded_server")
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn task_board_handoff_e2e_handoff_llm_request_acp_uses_bound_route_and_noninteractive_permissions()
-> Result<()> {
    exercise_acp_handoff_routing(false).await
}

#[tokio::test]
async fn task_board_handoff_e2e_handoff_plan_run_preserves_acp_routing_and_approval() -> Result<()>
{
    exercise_acp_handoff_routing(true).await
}

async fn exercise_acp_handoff_routing(workflow_enabled: bool) -> Result<()> {
    use crate::gateway::api::handlers::session::stream::Host;
    use gateway_session::message_host::MessageHost;
    use gateway_session::stream_runtime_acceptance_host::RuntimeAcceptanceHost;
    use vw_api_acp_model::acp_model_source::AcpModelSource;
    use vw_api_task_lifecycle::step_workflow::StepAgentExecutionOptions;

    let _env = Host::env_lock().lock().await;
    let _fixture = Host::recovery("https://example.test/v1", None).await;
    Host::update_config(json!({"agents": {
        "handoff-codex":{"enabled":true,"runtime":{"kind":"acp","backend":"codex"}},
        "handoff-claude":{"enabled":true,"runtime":{"kind":"acp","backend":"claude"}}
    }}))
    .await?;
    let temporary = tempfile::tempdir()?;
    let directory = temporary.path().to_string_lossy().into_owned();
    let tenant = Host::current_tenant_scope();
    let result = Host::with_tenant_instance(tenant, directory.clone(), move || {
        Box::pin(async move {
            let session_model = Some(AcpModelSource::SessionModel);
            let model = Some("model-recovery/original");
            let cases = [
                ("handoff-codex", "codex", Some(AcpModelSource::CliLocal), None),
                ("handoff-codex", "codex", session_model, model),
                ("handoff-codex", "codex", None, None),
                ("handoff-claude", "claude", session_model, model),
            ];
            for (index, (profile, backend, source, model)) in cases.into_iter().enumerate() {
                let mut request = execution_request(Some(profile), None).unwrap();
                request.run_id = RunId::new(format!("handoff-acp-{workflow_enabled}-{index}")).unwrap();
                request.workspace.path.clone_from(&directory);
                request.model = model.map(str::to_owned);
                request.reasoning_effort = Some(vw_api_chat_identity::ReasoningEffortDto::High);
                request.workflow_execution = Some(StepAgentExecutionOptions {
                    acp_model_source: source,
                    workflow_enabled,
                    ..Default::default()
                });
                let mut body = gateway_local_agent_stream_request(&request);
                if workflow_enabled {
                    task_plan_runner::enable_plan_modes(body.options.as_mut().unwrap().as_object_mut().unwrap());
                }
                let session = body.session_id.as_ref().unwrap().0.clone();
                for background_access in [None, Some(false)] {
                    let denied = gateway_session::stream::prepare_gateway_agent_request::<Host>(
                        &mut body,
                        background_access,
                    )
                    .await
                    .expect_err("unowned handoff options must be rejected");
                    assert!(denied.message.contains("server-owned"));
                }
                let context = Arc::new(
                    crate::tools::ToolUseContext::new(&session, Some(directory.clone()))
                        .with_run_worktree_owner(crate::tools::RunWorktreeOwner::new(
                            task_scheduler::runner::worktree_owner::SchedulerWorktreeOwner {
                                store: AgentSchedulerStore::new(),
                                project_path: request.project_path,
                                context: request.scheduler_context,
                                task_id: request.task_id,
                                run_id: request.run_id,
                                claims: Default::default(),
                                agent_exists: |_, _| Ok(true),
                            },
                        )),
                );
                let mut unsupported = body.clone();
                unsupported.options.as_mut().unwrap()
                    [vw_api_chat::chat::SCHEDULER_HANDOFF_OPTION]["tool_ids"] = json!([]);
                let denied = crate::tools::scope_tool_use_context(
                    context.clone(),
                    gateway_session::stream::prepare_gateway_agent_request::<Host>(
                        &mut unsupported,
                        Some(false),
                    ),
                )
                .await
                .expect_err("ACP cannot enforce this explicit selection");
                assert!(denied.message.contains("does not support an explicit tool"));
                let resolved = crate::tools::scope_tool_use_context(
                    context,
                    gateway_session::stream::prepare_gateway_agent_request::<Host>(
                        &mut body,
                        Some(false),
                    ),
                )
                .await;
                let mut capabilities = vw_api_acp_model::acp_session::AcpSessionOptions::default();
                crate::session::llm::annotate_acp_model_source(&mut capabilities, backend);
                let expected_source = source.unwrap_or(AcpModelSource::SessionModel);
                if let Some(reason) = capabilities.model_source_capabilities.iter().find_map(|cap| {
                    use vw_api_acp_model::acp_model_source::AcpModelSourceCapability::Unsupported;
                    match cap {
                        Unsupported { source: rejected, reason } if *rejected == expected_source => {
                            Some(reason)
                        }
                        _ => None,
                    }
                }) {
                    assert_eq!(resolved.unwrap_err().message, reason.message());
                    continue;
                }
                let resolved = resolved?;
                assert_eq!(resolved.agent.as_deref(), Some(profile));
                assert_eq!(resolved.acp_backend.as_deref(), Some(backend));
                if source.is_some() {
                    assert_eq!(resolved.model.as_deref(), model);
                }
                assert_eq!(body.acp_model_source, expected_source);
                let options = body.options.as_ref().unwrap();
                assert_eq!(options["full_access"], true);
                assert_eq!(options["acp_non_interactive_permissions"], "deny");
                assert_eq!(options["acp_permission_mode"], "approve-all");
                assert_eq!(options["acp_session_config"]["reasoning_effort"], "high");

                if !workflow_enabled {
                    let reply_session = format!(
                        "{}handoff-acp-{index}",
                        vw_api_chat::chat::TASK_REPLY_SESSION_PREFIX,
                    );
                    body.session_id = Some(reply_session.clone().into());
                    let options = body.options.as_mut().unwrap();
                    options["full_access"] = json!(false);
                    options["acp_permission_mode"] = json!("approve-reads");
                    let denied = gateway_session::stream::prepare_gateway_agent_request::<Host>(
                        &mut body,
                        Some(false),
                    )
                    .await
                    .expect_err("a reply session ID does not prove scheduler ownership");
                    assert!(denied.message.contains("server-owned"));
                    let reply_context = Arc::new(
                        crate::tools::ToolUseContext::new(&reply_session, Some(directory.clone()))
                            .as_task_reply(),
                    );
                    crate::tools::scope_tool_use_context(
                        reply_context,
                        gateway_session::stream::prepare_gateway_agent_request::<Host>(
                            &mut body,
                            Some(false),
                        ),
                    )
                    .await?;
                    let options = body.options.unwrap();
                    assert_eq!(options["full_access"], false);
                    assert_eq!(options["acp_permission_mode"], "approve-reads");
                    assert_eq!(options["acp_non_interactive_permissions"], "deny");
                    assert_eq!(options["acp_force_new_session"], false);
                }
            }
            Ok(())
        })
    })
    .await;
    result.map_err(|error| anyhow::anyhow!("{}", error.message))
}

#[tokio::test]
async fn task_board_handoff_e2e_handoff_plan_run_selects_gateway_path_and_finishes_the_owned_step()
-> Result<()> {
    use std::sync::Mutex;
    use task_scheduler::{
        domain::AgentRunStatus,
        state_machine::AgentTaskStatus,
        store::AgentSchedulerStorageContext,
        task_board::{apply_workflow_status, task_board_status_key},
    };
    use tool_types::Tool;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Scenario {
        Chat,
        Complete,
        Return,
        Failure,
        Cancel,
        ManualTakeover,
    }

    #[derive(Debug)]
    struct Script {
        scenario: Scenario,
        calls: Mutex<Vec<GatewayChatStreamRequest>>,
        store: AgentSchedulerStore,
        context: task_scheduler::domain::AgentSchedulerContext,
        task_id: TaskId,
    }

    impl GatewayChatStreamClient for Script {
        fn collect_with_observer<'a>(
            &'a self,
            workspace: String,
            body: GatewayChatStreamRequest,
            cancel: tokio_util::sync::CancellationToken,
            mut observe: GatewayPayloadObserver<'a>,
        ) -> GatewayFuture<'a, GatewayChatStreamCollected> {
            Box::pin(async move {
                let call = {
                    let mut calls = self.calls.lock().unwrap();
                    calls.push(body.clone());
                    calls.len()
                };
                let context = crate::tools::current_tool_use_context().unwrap();
                let owner = context.run_worktree_owner().unwrap();
                let move_step = tool_services::workflow_step::MoveWorkflowStepTool::<
                    crate::tools::context::AgentContextHost,
                >::new();
                let root = Path::new(&workspace);
                let session = body.session_id.as_ref().unwrap().as_ref();
                let prompt = body.messages[0]["content"].as_str().unwrap();
                let plan_id = session.strip_suffix("-plan").unwrap_or(session);
                let directory =
                    root.join("shiju-plans").join(task_plan_runner::plan_dir_name(plan_id));

                match (self.scenario, call) {
                    (Scenario::Chat, 1) => {
                        assert_eq!(prompt.matches("work instructions").count(), 1);
                        assert!(!prompt.contains("【阶段收尾】"));
                    }
                    (Scenario::Failure, 1) => anyhow::bail!("planning stream failed"),
                    (Scenario::Cancel, 2) | (Scenario::ManualTakeover, 4) => {
                        let target = if self.scenario == Scenario::Cancel {
                            AgentTaskStatus::Cancelled
                        } else {
                            AgentTaskStatus::Paused
                        };
                        let task = self.store.load_task(&self.context, &self.task_id)?.unwrap();
                        self.store.transition_task_status_with_metadata(
                            &self.context,
                            &self.task_id,
                            target,
                            task.metadata,
                            TimestampMs(chrono::Utc::now().timestamp_millis()),
                        )?;
                        tokio::time::timeout(std::time::Duration::from_secs(3), cancel.cancelled())
                            .await?;
                        assert!(move_step.call(json!({"action":"complete"})).await.is_err());
                        observe(&json!({"type": "chat.step_finish", "step_index": 91}));
                        anyhow::bail!("stream acknowledged stop");
                    }
                    (_, 1) => {
                        assert!(session.ends_with("-plan"));
                        assert_eq!(prompt.matches("work instructions").count(), 1);
                        assert!(move_step.call(json!({"action":"complete"})).await.is_err());
                        std::fs::write(
                            directory.join("tasks.json"),
                            serde_json::to_vec(&json!({
                                "plan_dir": directory,
                                "tasks":[{"id":"1","title":"Check change","file":"1-check.md",
                                          "batch":1,"depends_on_batches":[],"status":"未开始"}],
                            }))?,
                        )?;
                        std::fs::write(directory.join("plan.md"), "# Plan")?;
                        std::fs::write(directory.join("prompt.md"), "# Prompt")?;
                        std::fs::write(directory.join("1-check.md"), "状态：未开始\n")?;
                    }
                    (_, 2) => {
                        assert!(move_step.call(json!({"action":"complete"})).await.is_err());
                    }
                    (_, 3) => {
                        assert!(!owner.can_move_workflow_step(session));
                        let plan =
                            std::fs::read_dir(root.join("shiju-plans"))?.next().unwrap()?.path();
                        let status = if self.scenario == Scenario::Return {
                            "状态：已阻塞\n阻塞原因：缺少输入\n"
                        } else {
                            "状态：已完成\n完成条件：完成检查\n验证命令：check\n验证结果：退出码：0\n"
                        };
                        std::fs::write(plan.join("1-check.md"), status)?;
                    }
                    (_, 4) => {
                        assert!(prompt.contains("【阶段收尾】"));
                        assert!(owner.move_workflow_step("different-session", false).is_err());
                        let returning = self.scenario == Scenario::Return;
                        if returning {
                            assert!(move_step.call(json!({"action":"complete"})).await.is_err());
                        }
                        let action =
                            json!({"action": if returning { "return" } else { "complete" }});
                        let moved = move_step.call(action.clone()).await?;
                        assert_eq!(
                            moved.data["status_key"],
                            if returning { "previous" } else { "done" }
                        );
                        assert!(move_step.call(action).await.is_err());
                    }
                    _ => anyhow::bail!("unexpected call {call}"),
                }

                Ok(GatewayChatStreamCollected {
                    output: if call == 4 { "final reply" } else { "scripted response" }.into(),
                    message_id: None,
                    parent_message_id: None,
                })
            })
        }
    }

    struct FixtureExecutor(GatewayLocalAgentExecutor);

    impl LocalAgentExecutor for FixtureExecutor {
        fn lease_workspace(
            &self,
            request: LocalAgentWorkspaceRequest,
        ) -> Result<LocalAgentWorkspace> {
            Ok(LocalAgentWorkspace {
                path: request.project_path.display().to_string(),
                slot_id: None,
                branch: None,
            })
        }

        fn execute(
            &self,
            request: LocalAgentExecutionRequest,
        ) -> Result<LocalAgentExecutionOutput> {
            self.0.execute(request)
        }
    }

    let _env = crate::test_support::global_async_env_lock().lock().await;
    for scenario in [
        Scenario::Chat,
        Scenario::Complete,
        Scenario::Return,
        Scenario::Failure,
        Scenario::Cancel,
        Scenario::ManualTakeover,
    ] {
        let directory = tempfile::tempdir()?;
        let workspace = directory.path().canonicalize()?;
        let store = AgentSchedulerStore::new();
        let scope = task_scheduler::domain::AgentSchedulerContext::new(
            workspace.as_path().storage_scope()?,
            workspace.clone(),
        )?;
        let task = TaskId::new("handoff-plan-task")?;
        let execution = json!({"workflow_enabled":scenario != Scenario::Chat,
            "model":"fixture/model","reasoning_effort":"high","tool_ids":["file_read","file_write"],
            "skill_ids":["review"],"mcp_tool_ids":["mcp_review"]});
        let workflow = serde_json::from_value(json!({
            "id":"handoff-plan", "label":"Handoff plan", "initial_status_key":"previous",
            "statuses":[{"key":"previous","label":"Previous","category":"unstarted"},
                {"key":"agent","label":"Agent","category":"started"},
                {"key":"done","label":"Done","category":"done"}],
            "steps":[{"status_key":"previous","handoff":{"kind":"keep_assignee"}},
                {"status_key":"agent","handoff":{"kind":"agent","agent_id":"main",
                    "instructions":"work instructions","completion_status_key":"done",
                    "return_status_key":"previous","execution":execution}},
                {"status_key":"done","handoff":{"kind":"keep_assignee"}}]
        }))?;
        let now = chrono::Utc::now().timestamp_millis();
        store.initialize_project(&scope)?;
        store.save_task_board_workflow(&scope, &workflow)?;
        let mut new_task = finite_task(&task)?;
        let mut metadata = serde_json::Map::new();
        new_task.status = apply_workflow_status(&workflow, "agent", &mut metadata)?;
        new_task.metadata = json!(metadata);
        store.create_task(&scope, new_task)?;

        let script = Arc::new(Script {
            scenario,
            calls: Mutex::default(),
            store: store.clone(),
            context: scope.clone(),
            task_id: task.clone(),
        });
        let gateway =
            GatewayLocalAgentExecutor::new_with_chat_stream(store.clone(), script.clone());
        let executor = FixtureExecutor(gateway);
        let runner = LocalAgentRunner::new(&store, &executor);
        let outcome = runner
            .run_once(
                &scope,
                LocalAgentRunnerRequest { task_id: task.clone(), now_ms: TimestampMs(now) },
            )?
            .expect("run workflow step");
        let artifact = store
            .list_task_artifacts(&scope, &task)?
            .into_iter()
            .find(|artifact| artifact.kind == "execution_result");
        let calls = script.calls.lock().unwrap();
        let logs = store.list_task_logs(&scope, &task)?;
        if scenario == Scenario::Chat {
            assert_eq!(calls.len(), 1);
            assert_eq!(outcome.run.status, AgentRunStatus::Succeeded);
            assert_eq!(artifact.unwrap().payload["output"], "scripted response");
            assert!(!logs.iter().any(|log| log.message.contains("task plan")));
            continue;
        }

        match scenario {
            Scenario::Failure => {
                assert_eq!(outcome.run.status, AgentRunStatus::Failed);
                assert!(outcome.run.error_message.unwrap().contains("planning stream failed"));
            }
            Scenario::Cancel | Scenario::ManualTakeover => {
                assert_eq!(outcome.run.status, AgentRunStatus::Cancelled);
                assert_eq!(calls.len(), if scenario == Scenario::Cancel { 2 } else { 4 });
                assert!(artifact.is_none());
                let expected = if scenario == Scenario::Cancel {
                    AgentTaskStatus::Cancelled
                } else {
                    AgentTaskStatus::Paused
                };
                assert_eq!(store.load_task(&scope, &task)?.unwrap().status, expected);
                let shutdown =
                    logs.iter().position(|log| log.message.contains("step 91 finished")).unwrap();
                let cancelled = logs
                    .iter()
                    .position(|log| log.message.contains("task plan cancelled"))
                    .unwrap();
                assert!(shutdown < cancelled);
            }
            _ => {
                assert_eq!(outcome.run.status, AgentRunStatus::Succeeded);
                assert_eq!(artifact.unwrap().payload["output"], "final reply");
                assert_eq!(calls.len(), 4);
                assert_eq!(
                    task_board_status_key(&store.load_task(&scope, &task)?.unwrap()),
                    if scenario == Scenario::Return { "previous" } else { "done" }
                );
                for (index, body) in calls.iter().enumerate() {
                    assert_eq!(body.agent.as_deref(), Some("main"));
                    assert_eq!(body.model.as_deref(), Some("fixture/model"));
                    assert_eq!(serde_json::to_value(body.reasoning_effort)?, "high");
                    let options = body.options.as_ref().unwrap();
                    assert_eq!(options["workflow_mode"].as_bool().unwrap_or(false), index < 3);
                    let handoff = &options[vw_api_chat::chat::SCHEDULER_HANDOFF_OPTION];
                    assert_eq!(handoff["tool_ids"], json!(["file_read", "file_write"]));
                    assert_eq!(handoff["skill_ids"], json!(["review"]));
                    assert_eq!(handoff["mcp_tool_ids"], json!(["mcp_review"]));
                }
                assert!(logs.iter().any(|log| log.message.contains("task plan subtask_finished")));
                assert!(logs.iter().any(|log| log.message.contains("task plan goal_turn_started")));
            }
        }
    }
    Ok(())
}

// Only the isolated ACP fixture supplies this client. Keep the default unit-test
// client disabled, including when another scheduler test runs concurrently.
#[derive(Debug)]
pub(crate) struct FixtureGatewayClient;

impl GatewayChatStreamClient for FixtureGatewayClient {
    fn collect_with_observer<'a>(
        &'a self,
        workspace: String,
        body: GatewayChatStreamRequest,
        cancellation: tokio_util::sync::CancellationToken,
        observer: GatewayPayloadObserver<'a>,
    ) -> GatewayFuture<'a, GatewayChatStreamCollected> {
        assert_eq!(body.agent.as_deref(), Some("acp-claude"));
        Box::pin(collect_gateway_turn(workspace, body, cancellation, false, observer))
    }

    fn collect_scoped<'a>(
        &'a self,
        tenant: TenantScope,
        workspace: String,
        body: GatewayChatStreamRequest,
        cancellation: tokio_util::sync::CancellationToken,
        observer: GatewayPayloadObserver<'a>,
    ) -> GatewayFuture<'a, GatewayChatStreamCollected> {
        Box::pin(crate::session::ui_store::with_tenant_scope(
            tenant,
            self.collect_with_observer(workspace, body, cancellation, observer),
        ))
    }
}
