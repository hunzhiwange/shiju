//! 测试网关执行器的请求转换、流事件处理、取消与结果归档。
//! 脚本化事件流覆盖完成、失败与取消，确保最终归档不依赖用户可见文本解析。

use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use serde_json::json;
use vw_api_transport::common::TimestampMs;

use super::*;
use task_scheduler::gateway_executor_contract_tests::{execution_request, finite_task};
use crate::agent_scheduler::domain::{RunId, TaskId};
use crate::agent_scheduler::store::runs::ClaimTaskRunRequest;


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
    // The controlled peer exercises host callbacks without a supplier model or credentials.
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

#[test]
fn gateway_real_chat_client_is_disabled_in_unit_tests() -> Result<()> {
    let chat = RealGatewayChatStreamClient;
    let chat_error = run_gateway_future(
        "real chat stub",
        async move { chat.collect_with_observer(
            "/repo".to_string(),
            gateway_local_agent_stream_request(&execution_request(None, None)?),
            tokio_util::sync::CancellationToken::new(),
            Box::new(|_| {}),
        ).await },
    )
    .expect_err("real chat stream is disabled");
    assert!(chat_error.to_string().contains("disabled in tests"));
    Ok(())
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
                        context: task_scheduler::domain::AgentSchedulerContext::new(task_scheduler::store::AgentSchedulerStorageContext::storage_scope(owned_path.as_path())?, owned_path.clone())?,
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
                // Shutdown drops all in-memory ownership; recovery keeps the checkout and artifact.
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
fn handoff_llm_request_preserves_named_cli_profile() -> Result<()> {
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
async fn handoff_llm_request_native_validates_capabilities_before_model_io() -> Result<()> {
    use crate::gateway::api::handlers::session::stream::{
        Host, collect_scheduler_gateway_chat_stream,
    };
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
    })).await?;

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
    ] {
        let mut request = execution_request(Some("main"), None)?;
        request.run_id = RunId::new(format!("handoff-run-{index}"))?;
        request.project_path = path.clone();
        request.workspace.path.clone_from(&directory);
        request.model = Some(
            if index == 5 { "model-recovery/missing" } else { "model-recovery/original" }.into(),
        );
        request.prompt = "Work instructions occur once; do not use @{tool:unavailable}.".into();
        request.workflow_execution = Some(serde_json::from_value(selection)?);
        let body = gateway_local_agent_stream_request(&request);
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
        let context = Arc::new(
            crate::tools::ToolUseContext::new(&session, Some(directory.clone()))
                .with_run_worktree_owner(crate::tools::RunWorktreeOwner::new(owner)),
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
            collect_scheduler_gateway_chat_stream(
                directory.clone(),
                body,
                tokio_util::sync::CancellationToken::new(),
                |_| {},
            ),
        )
        .await;
        let captured = Host::captured(&session);
        if let Some(error) = error {
            let actual = result.expect_err("invalid selection must fail");
            assert!(actual.message.contains(error), "{}", actual.message);
            assert!(captured.is_empty());
            continue;
        }
        assert_eq!(result?.output, "done");
        assert_eq!(captured.len(), 1);
        let captured = &captured[0];
        assert_eq!(captured.model.as_deref(), Some("model-recovery/original"));
        let messages = serde_json::to_string(&captured.messages)?;
        assert_eq!(messages.matches("Work instructions occur once").count(), 1);
        assert_eq!(messages.matches("CAPTURED_REVIEW_SKILL").count(), usize::from(index == 0));
        assert!(captured.tool_specs.iter().any(|tool| tool.id == "move_workflow_step"));
        assert_eq!(captured.tool_specs.iter().any(|tool| tool.id == "file_read"), index == 0);
        let mcp = captured.tool_specs.iter().find(|tool| tool.id == "tool_search");
        assert_eq!(mcp.is_some(), index == 0);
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
async fn handoff_llm_request_acp_uses_bound_route_and_noninteractive_permissions() -> Result<()> {
    use crate::gateway::api::handlers::session::stream::Host;
    use gateway_session::message_host::MessageHost;
    use gateway_session::stream_runtime_acceptance_host::RuntimeAcceptanceHost;
    use vw_api_acp_model::acp_model_source::AcpModelSource;

    let _env = Host::env_lock().lock().await;
    let _fixture = Host::recovery("https://example.test/v1", None).await;
    Host::update_config(json!({"agents": {
        "handoff-codex":{"enabled":true,"runtime":{"kind":"acp","backend":"codex"}}
    }}))
    .await?;
    let temporary = tempfile::tempdir()?;
    let directory = temporary.path().to_string_lossy().into_owned();
    let tenant = Host::current_tenant_scope();
    let result = Host::with_tenant_instance(tenant, directory.clone(), move || {
        Box::pin(async move {
            for (index, source, model) in [
                (0, AcpModelSource::CliLocal, None),
                (1, AcpModelSource::SessionModel, Some("model-recovery/original")),
            ] {
                let mut request = execution_request(Some("handoff-codex"), None).unwrap();
                request.run_id = RunId::new(format!("handoff-acp-{index}")).unwrap();
                request.workspace.path.clone_from(&directory);
                request.model = model.map(str::to_owned);
                request.reasoning_effort = Some(vw_api_chat_identity::ReasoningEffortDto::High);
                request.workflow_execution =
                    Some(serde_json::from_value(json!({"acp_model_source":source})).unwrap());
                let mut body = gateway_local_agent_stream_request(&request);
                let session = body.session_id.as_ref().unwrap().0.clone();
                let denied =
                    gateway_session::stream::prepare_gateway_agent_request::<Host>(&mut body, None)
                        .await
                        .err()
                        .expect("public options must be rejected");
                assert!(denied.message.contains("server-owned"));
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
                crate::session::llm::annotate_acp_model_source(&mut capabilities, "codex");
                if let Some(reason) = capabilities.model_source_capabilities.iter().find_map(|cap| {
                    use vw_api_acp_model::acp_model_source::AcpModelSourceCapability::Unsupported;
                    match cap {
                        Unsupported { source: rejected, reason } if *rejected == source => Some(reason),
                        _ => None,
                    }
                }) {
                    assert_eq!(resolved.unwrap_err().message, reason.message());
                    continue;
                }
                let resolved = resolved?;
                assert_eq!(resolved.agent.as_deref(), Some("handoff-codex"));
                assert_eq!(resolved.acp_backend.as_deref(), Some("codex"));
                assert_eq!(resolved.model.as_deref(), model);
                assert_eq!(body.acp_model_source, source);
                let options = body.options.unwrap();
                assert_eq!(options["full_access"], false);
                assert_eq!(options["acp_non_interactive_permissions"], "deny");
                assert_eq!(options["acp_permission_mode"], "approve-reads");
                assert_eq!(options["acp_session_config"]["reasoning_effort"], "high");
            }
            Ok(())
        })
    })
    .await;
    result.map_err(|error| anyhow::anyhow!("{}", error.message))
}
