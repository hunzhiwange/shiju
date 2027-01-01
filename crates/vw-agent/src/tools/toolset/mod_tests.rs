use super::*;
use crate::app::agent::config::Config;
use crate::app::agent::runtime::NativeRuntime;
use crate::app::agent::security::SecurityPolicy;
use crate::app::agent::tools::traits::Tool;
use runtime_types::RuntimeAdapter;
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

fn test_config(workspace: &Path) -> Config {
    Config {
        workspace_dir: workspace.to_path_buf(),
        config_path: workspace.join(".vibewindow.json"),
        ..Config::default()
    }
}

fn tool_names(tools: &[Box<dyn Tool>]) -> Vec<&str> {
    tools.iter().map(|tool| tool.name()).collect()
}

#[tokio::test]
async fn block_on_bridges_when_called_inside_tokio_runtime() {
    let value = block_on(async { 42 });
    assert_eq!(value, 42);
}

#[test]
fn all_tools_wrapper_registers_default_network_tools() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let root_config = test_config(&workspace);
    let security = Arc::new(SecurityPolicy::default());

    let tools = all_tools(
        Arc::new(root_config.clone()),
        &security,
        &root_config.browser,
        &root_config.http_request,
        &root_config.web_fetch,
        &workspace,
        &HashMap::new(),
        None,
        &root_config,
        Some("  "),
    );
    let names = tool_names(&tools);

    assert!(names.contains(&"browser_open"));
    assert!(names.contains(&"browser"));
    assert!(names.contains(&"http_request"));
    assert!(names.contains(&"web_search_tool"));
    assert!(!names.contains(&"web_fetch"));
    assert!(names.contains(&"batch"));
}

#[test]
fn retired_tools_are_absent_even_when_explicitly_requested() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ToolRuntimeContext::new("tool-catalog", Some(dir.path().display().to_string()));
    let specs = tool_specs_for_context(&ctx);
    let retired = [
        "git_operations",
        "ls",
        "enter_worktree",
        "exit_worktree",
        "EnterWorktree",
        "ExitWorktree",
    ];
    let allowed = crate::session::processor::allowed_tool_ids_for_request_from_specs(
        &specs,
        &json!({"allowed_tools": retired}),
    );
    for id in retired {
        assert!(!allowed.contains(id), "unexpected tool or alias {id}");
    }
    for id in ["file_read", "glob", "grep"] {
        assert!(allowed.contains(id), "missing read-only tool {id}");
    }
}

#[test]
fn coding_turn_defers_optional_builtins_and_omits_workflow_actions() {
    let dir = tempfile::tempdir().unwrap();
    let ctx =
        ToolRuntimeContext::new("parent-session", Some(dir.path().to_string_lossy().to_string()));
    let config = test_config(dir.path());
    let (tools, context) = execution_environment_for_config(&ctx, Arc::new(config));
    let exposure = tool_assembly::exposure::TurnToolExposure::new(context.as_ref(), "");
    let specs = exposure.apply(tools.iter().map(|tool| tool.spec()).collect());
    let mut deferred = vec![
        "Browser",
        "BrowserOpen",
        "WebSearch",
        "http_request",
        "create_thread",
        "fork_thread",
        "list_threads",
        "read_thread",
        "send_message_to_thread",
        "set_thread_title",
        "set_thread_pinned",
        "set_thread_archived",
        "wait_threads",
        "read_task_board",
        "manage_task_board",
        "pdf_read",
        "screenshot",
        "image_asset_read",
        "Config",
        "McpStatus",
        "Sleep",
        "glob",
        "grep",
        "file_edit",
        "file_write",
    ];
    for id in ["SessionTool", "handoff_thread", "move_workflow_step"] {
        assert!(!specs.iter().any(|spec| spec.id == id));
    }
    if specs.iter().any(|spec| spec.id == config_tools::COMPUTER_CONTROL_TOOL_ID) {
        deferred.push(config_tools::COMPUTER_CONTROL_TOOL_ID);
    }
    let direct = [
        "bash",
        "bash_wait",
        "bash_cancel",
        "file_read",
        "apply_patch",
        "skill",
        "AskUserQuestion",
        "TodoRead",
        "TodoWrite",
        "AgentTool",
        "tool_search",
        "batch",
    ];
    let allowed = crate::session::processor::allowed_tool_ids_for_request_from_specs(
        &specs,
        &json!({"allowed_tools": config_tools::DEFAULT_ENABLED_TOOL_IDS}),
    );
    let mut authorized =
        specs.iter().filter(|spec| allowed.contains(&spec.id)).cloned().collect::<Vec<_>>();
    exposure.defer_coding_tools(&mut authorized, context.as_ref(), context.security());
    let discovery = tool_assembly::tool_search::ToolDiscoverySession::new(authorized);
    let first = discovery.exposed_specs();
    assert_eq!(discovery.authorized_specs().len(), direct.len() + deferred.len());
    assert_eq!(first.len(), 12);
    for id in direct {
        assert!(first.iter().any(|spec| spec.id == id), "missing {id}");
    }
    for id in deferred {
        assert!(discovery.authorizes(id), "missing {id}");
        assert!(!first.iter().any(|spec| spec.id == id), "prematurely exposed {id}");
    }

    for id in ["glob", "grep", "file_edit", "file_write"] {
        assert!(config_tools::BUILTIN_REQUIRED_TOOL_IDS.contains(&id));
        discovery.search(json!({"query": id, "limit": 1})).unwrap();
        let loaded = discovery.exposed_specs().into_iter().find(|spec| spec.id == id).unwrap();
        let original = specs.iter().find(|spec| spec.id == id).unwrap();
        assert_eq!(loaded.input_schema, original.input_schema);
        assert_eq!(loaded.aliases, original.aliases);
        assert_eq!(loaded.read_only, original.read_only);
    }

    let disabled = crate::session::processor::allowed_tool_ids_for_request_from_specs(
        &specs,
        &json!({"disable_tools": true}),
    );
    assert!(disabled.is_empty());
}

#[test]
fn live_main_and_butler_keep_search_but_respect_explicit_filters() {
    use crate::tools::tool_search::ToolDiscoverySession;
    for agent in ["main", config_agent::SHIJU_BUTLER_AGENT_KEY] {
        let context = ToolUseContext::new("live", None).with_agent_name(agent);
        let exposure = tool_assembly::exposure::TurnToolExposure::new(&context, "");
        let specs = exposure.apply(
            ["tool_search", "Config", "cron_list", "move_workflow_step"]
                .map(|id| ToolSpec::new(id, id, json!({})))
                .to_vec(),
        );
        for (options, search) in [
            (json!({}), true),
            (json!({"allowed_tools": ["tool_search", "cron_list", "Config"]}), true),
            (json!({"allowed_tools": ["cron_list", "Config"]}), false),
        ] {
            let allowed = crate::session::processor::allowed_tool_ids_for_request_from_specs(
                &specs, &options,
            );
            let discovery = ToolDiscoverySession::new(
                specs.iter().filter(|spec| allowed.contains(&spec.id)).cloned().collect(),
            );
            let first = discovery.exposed_specs();
            let visible = |id: &str| first.iter().any(|spec| spec.id == id);
            assert_eq!(visible("tool_search"), search);
            assert_eq!(visible("cron_list"), !search);
            assert_eq!(visible("Config"), !search || agent == config_agent::SHIJU_BUTLER_AGENT_KEY);
            assert!(!visible("move_workflow_step"));
        }
    }
}

#[test]
fn child_inherits_only_configured_authorized_tools_without_loading_them_for_parent() {
    use crate::tools::tool_search::ToolDiscoverySession;
    let mut edit = ToolSpec::new("file_edit", "Edit", json!({}));
    edit.exposure = vw_api_tools::ToolExposure::Deferred;
    let mut client = ToolSpec::new("client", "Client", json!({}));
    client.source = vw_api_tools::ToolSource::Client;
    client.exposure = vw_api_tools::ToolExposure::Deferred;
    let mut hidden = ToolSpec::new("hidden", "Hidden", json!({}));
    hidden.exposure = vw_api_tools::ToolExposure::Hidden;
    let query = "mcp__rustcodegraph__rustcodegraph_query";
    let sync = "mcp__rustcodegraph__rustcodegraph_sync";
    let graph = |id: &str| {
        let mut spec = ToolSpec::new(id, "Graph", json!({}));
        spec.source = vw_api_tools::ToolSource::Mcp;
        spec.exposure = vw_api_tools::ToolExposure::Deferred;
        spec
    };
    let search = ToolSpec::new("tool_search", "Search", json!({}));
    let parent = ToolUseContext::new("parent", None)
        .with_tool_discovery(Arc::new(ToolDiscoverySession::new(vec![
            search, edit, client, hidden, graph(query), graph(sync),
        ])))
        .with_tool_exposure_snapshot(["tool_search".into()]);
    assert!(!parent.tool_is_exposed("file_edit"));
    assert!(parent.tool_is_delegable("file_edit"));
    assert!(!parent.tool_is_exposed(query));
    assert!(parent.tool_is_delegable(query));
    assert!(!parent.clone().with_tool_exposure_snapshot(Vec::new()).tool_is_delegable(query));
    let inherited = parent.delegable_tool_ids();
    for id in ["file_edit", "tool_search", query, sync] {
        assert!(inherited.iter().any(|tool| tool == id));
    }
    for id in ["file_write", "client", "hidden", "mcp__rustcodegraph__rustcodegraph_node"] {
        assert!(!inherited.iter().any(|tool| tool == id));
        assert!(!parent.tool_is_delegable(id));
    }
    let child = parent.clone().for_child("child".into(), vec!["file_edit".into()]);
    assert!(!child.tool_is_delegable("tool_search"));
    assert!(!child.tool_is_delegable(query));
    assert!(!parent.with_tool_exposure_snapshot(Vec::new()).tool_is_delegable("file_edit"));
}

#[test]
fn restricted_toolset_can_exclude_thread_tools() {
    let specs = vec![
        ToolSpec::new("create_thread", "Visible tasks", json!({"type": "object"})),
        ToolSpec::new("file_read", "Read files", json!({"type": "object"})),
    ];

    let allowed = crate::session::processor::allowed_tool_ids_for_request_from_specs(
        &specs,
        &json!({"disable_tools": true, "allowed_tools": ["file_read"]}),
    );

    assert!(!allowed.contains("file_read"));
    assert!(!allowed.contains("create_thread"));
}

#[tokio::test]
async fn workflow_and_goal_sessions_inherit_recursive_agent_tool_controls() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path();
    let config = Arc::new(test_config(workspace));
    let delegate_agents = enabled_delegate_agents(&config.agents);

    assert!(!delegate_agents.is_empty());
    assert!(
        delegate_agents
            .values()
            .all(|agent| agent.enabled && agent.allow_as_subagent && agent.max_depth > 0)
    );
    assert_eq!(agent_tool_parallel_limit(&config.agents, "main"), 4);

    for session_id in ["workflow-subtask-session", "goal-continuation-session"] {
        let ctx =
            ToolRuntimeContext::new(session_id, Some(workspace.to_string_lossy().to_string()));
        let (tools, tool_use_context) = execution_environment_for_config(&ctx, Arc::clone(&config));
        let agent_tool =
            tools.iter().find(|tool| tool.name() == "AgentTool").expect("AgentTool registered");
        let actions = agent_tool.parameters_schema()["properties"]["action"]["enum"]
            .as_array()
            .expect("AgentTool action enum")
            .clone();
        for action in ["launch", "run", "status", "wait", "stop"] {
            assert!(actions.iter().any(|value| value == action), "missing {action}");
        }

        let status = execute_tool_from_registry(
            &tools,
            "AgentTool",
            json!({"action": "status"}),
            tool_use_context,
        )
        .await
        .expect("session-bound AgentTool status");
        assert!(status.result.is_success());
        assert!(status.result.model_text().contains(r#""action":"status""#));
    }
}

#[test]
fn shell_outer_timeout_yield_does_not_cancel_process() {
    let dir = tempfile::tempdir().unwrap();
    let root = Some(dir.path().to_string_lossy().to_string());
    let context = ToolUseContext::new("outer-yield", root.clone()).with_full_access_enabled(true);
    let ctx = ToolRuntimeContext::new("outer-yield", root).with_tool_use_context(context);
    let started = execute_tool_call(
        "bash",
        &json!({
            "command": "printf yield-ready; exec sleep 60",
            "description": "outer timeout regression", "yield_time_ms": 250,
        })
        .to_string(),
        &ctx,
    )
    .unwrap();
    let id = started.data["process_id"].as_str().unwrap();
    let mut ready = started.clone();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !ready.data["output"].as_str().unwrap().contains("yield-ready")
        && std::time::Instant::now() < deadline
    {
        ready = execute_tool_call(
            "bash_wait",
            &json!({"process_id": id, "cursor": 0, "yield_time_ms": 250}).to_string(),
            &ctx,
        )
        .unwrap();
    }
    let waiting = execute_tool_call(
        "bash_wait",
        &json!({"process_id": id, "cursor": ready.data["next_cursor"], "yield_time_ms": 250})
            .to_string(),
        &ctx,
    )
    .unwrap();
    let cancelled =
        execute_tool_call("bash_cancel", &json!({"process_id": id}).to_string(), &ctx).unwrap();
    assert_eq!(ready.data["state"], "running");
    assert!(ready.data["output"].as_str().unwrap().contains("yield-ready"));
    assert_eq!(waiting.data["state"], "running");
    assert!(waiting.data["exit_code"].is_null());
    assert_eq!(cancelled.data["state"], "cancelled");
    eprintln!(
        "process={id} survived two yield deadlines and bridge runtimes; cancelled and reaped"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_plugin_compat_t57_toolset_bridge_preserves_turn_and_tenant() {
    let root = tempfile::tempdir().unwrap();
    let mut config = Config::default();
    config.workspace_dir = root.path().join("workspace");
    config.config_path = root.path().join("config/shiju.json");
    let tenant =
        vw_api_transport::TenantScope::new("snapshot-platform", "snapshot-company").unwrap();
    crate::session::ui_store::with_tenant_scope(tenant.clone(), async {
        let turn = crate::plugins::session_snapshot::PluginTurnSnapshot::capture(&config).unwrap();
        let context = Arc::new(
            ToolUseContext::new("snapshot-bridge", None).with_plugin_snapshot(turn.data.clone()),
        );
        super::super::scope_tool_use_context_sync(context, || {
            block_on(async {
                assert_eq!(crate::session::ui_store::current_tenant_scope(), tenant);
                assert!(
                    crate::tools::current_tool_use_context().unwrap().plugin_snapshot().is_some()
                );
                let options = crate::plugins::PluginDiscoveryOptions::new(
                    &config.workspace_dir,
                    config.config_path.parent().unwrap(),
                    config.plugins.clone(),
                );
                assert!(crate::plugins::session_snapshot::discover_for_runtime(&options).is_ok());
                let mut foreign = options;
                foreign.workspace_dir = root.path().join("foreign");
                assert!(crate::plugins::session_snapshot::discover_for_runtime(&foreign).is_err());
            })
        });
    })
    .await;
}

#[test]
fn execute_tool_call_with_file_delta_scope_fits_in_small_worker_stack() {
    let dir = tempfile::tempdir().unwrap();
    let sample = dir.path().join("README.md");
    std::fs::write(&sample, "hello shiju\n").unwrap();
    let root = dir.path().to_string_lossy().to_string();
    let config = test_config(dir.path());
    let use_ctx = ToolUseContext::new("small-stack-session", Some(root.clone()))
        .with_tool_call_id("call-small-stack".to_string());
    let ctx = ToolRuntimeContext::new("small-stack-session", Some(root))
        .with_tool_use_context(use_ctx)
        .with_file_delta_sink(|_| {})
        .with_test_config(config);

    // Must comfortably succeed well below macOS's default 2 MiB thread stack.
    let result = std::thread::Builder::new()
        .name("small-stack-tool-test".to_string())
        .stack_size(768 * 1024)
        .spawn(move || {
            execute_tool_call(
                "file_read",
                &json!({"path": sample.to_string_lossy()}).to_string(),
                &ctx,
            )
        })
        .unwrap()
        .join()
        .expect("tool execution should not overflow worker stack")
        .expect("file_read should succeed");

    assert!(result.is_success());
    assert!(result.model_text().contains("hello shiju"));
}

#[test]
fn default_tools_include_native_capability_tools() {
    let runtime: Arc<dyn RuntimeAdapter> = Arc::new(NativeRuntime::new());
    let tools = default_tools_with_runtime(Arc::new(SecurityPolicy::default()), runtime);
    let names = tools.iter().map(|tool| tool.name()).collect::<Vec<_>>();

    assert!(names.contains(&"bash_wait"));
    assert!(names.contains(&"bash_cancel"));
    assert!(names.contains(&"file_read"));
    assert!(names.contains(&"batch"));
}

#[cfg(all(not(target_arch = "wasm32"), feature = "rag-pdf"))]
#[path = "tool_comparison_tests.rs"]
mod tool_comparison_tests;
