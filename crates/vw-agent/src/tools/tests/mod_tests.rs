use super::*;
use serde_json::json;
use std::path::Path;
use tempfile::TempDir;

const MCP_TOOLSET_TOOL_ID: &str = "mcp__fixture_server__echo_tool_2fb49d0879816c90";

use tool_assembly::host_migration_35_mcp_fixture::write_mcp_toolset_workspace;

fn mcp_toolset_context(workspace: &Path) -> ToolRuntimeContext {
    ToolRuntimeContext::new("mcp-toolset-test", Some(workspace.to_string_lossy().to_string()))
}

#[test]
fn all_tools_excludes_browser_when_disabled() {
    tool_assembly::host_migration_35_factory_acceptance::all_tools_excludes_browser_when_disabled::<
        crate::tools::context::AgentContextHost,
    >();
}

#[test]
fn all_tools_includes_browser_when_enabled() {
    tool_assembly::host_migration_35_factory_acceptance::all_tools_includes_browser_when_enabled::<
        crate::tools::context::AgentContextHost,
    >();
}

#[test]
fn default_tools_all_have_descriptions() {
    tool_assembly::host_migration_35_factory_acceptance::default_tools_all_have_descriptions::<
        crate::tools::context::AgentContextHost,
    >();
}

#[test]
fn default_tools_all_have_schemas() {
    tool_assembly::host_migration_35_factory_acceptance::default_tools_all_have_schemas::<
        crate::tools::context::AgentContextHost,
    >();
}

#[test]
fn registry_specs_include_apply_patch_by_default() {
    let names: Vec<String> = registry::specs(None).into_iter().map(|spec| spec.id).collect();
    assert!(names.iter().any(|name| name == "apply_patch"));
}

#[test]
fn registry_specs_include_apply_patch_for_explicit_models() {
    let names: Vec<String> =
        registry::specs(Some("vibewindow/claude-3-opus")).into_iter().map(|spec| spec.id).collect();
    assert!(names.iter().any(|name| name == "apply_patch"));
}

#[test]
fn tool_spec_generation() {
    tool_assembly::host_migration_35_factory_acceptance::tool_spec_generation::<
        crate::tools::context::AgentContextHost,
    >();
}

#[test]
fn registry_specs_expose_bash_and_compact_search_surface() {
    let names: Vec<String> = registry::specs(None).into_iter().map(|spec| spec.id).collect();

    assert!(names.iter().any(|name| name == "bash"));
    assert!(!names.iter().any(|name| name == "shell"));
    assert!(!names.iter().any(|name| name == "process"));
    assert!(names.iter().any(|name| name == "glob"));
    assert!(names.iter().any(|name| name == "grep"));
    assert!(names.iter().any(|name| name == "Config"));
    assert!(names.iter().any(|name| name == "Sleep"));
    assert!(!names.iter().any(|name| name == "RemoteTrigger"));
    assert!(!names.iter().any(|name| name == "glob_search"));
    assert!(!names.iter().any(|name| name == "content_search"));
    assert!(!names.iter().any(|name| name == "codesearch"));
}

#[test]
fn mcp_toolset_tools_are_registered_from_config() {
    let tmp = TempDir::new().unwrap();
    let workspace = write_mcp_toolset_workspace(tmp.path());
    let specs = tool_specs_for_context(&mcp_toolset_context(&workspace));

    let spec = specs
        .iter()
        .find(|spec| spec.id == MCP_TOOLSET_TOOL_ID)
        .expect("configured MCP tool should be registered");

    assert_eq!(spec.display_name, "Fixture Server: Echo Tool");
    assert_eq!(spec.input_schema["required"], json!(["message"]));
    assert!(spec.read_only);
    assert!(!spec.destructive);
    assert!(spec.concurrency_safe);
}

#[test]
fn mcp_toolset_tools_can_be_executed_from_registry() {
    let tmp = TempDir::new().unwrap();
    let workspace = write_mcp_toolset_workspace(tmp.path());
    let result = execute_tool_call(
        MCP_TOOLSET_TOOL_ID,
        r#"{"message":"hello"}"#,
        &mcp_toolset_context(&workspace),
    )
    .expect("configured MCP tool should execute through the registry");

    assert!(result.is_success());
    assert_eq!(result.model_text(), "echo:hello");
    assert_eq!(result.data["server"], json!("Fixture Server"));
    assert_eq!(result.data["tool"], json!("Echo Tool"));
}

#[test]
fn all_tools_includes_agent_tool_when_agents_configured() {
    tool_assembly::host_migration_35_factory_acceptance::all_tools_includes_agent_tool_when_agents_configured::<crate::tools::context::AgentContextHost>();
}

#[test]
fn all_tools_includes_default_agent_tool_when_no_agents() {
    tool_assembly::host_migration_35_factory_acceptance::all_tools_includes_default_agent_tool_when_no_agents::<crate::tools::context::AgentContextHost>();
}

#[test]
fn all_tools_includes_default_agent_tool_when_only_primary_agents() {
    tool_assembly::host_migration_35_factory_acceptance::all_tools_includes_default_agent_tool_when_only_primary_agents::<crate::tools::context::AgentContextHost>();
}

#[test]
fn all_tools_registers_agent_tool_for_delegate_agents() {
    tool_assembly::host_migration_35_factory_acceptance::all_tools_registers_agent_tool_for_delegate_agents::<crate::tools::context::AgentContextHost>();
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn chat_knowledge_factory() {
    tool_assembly::host_migration_35_factory_acceptance::chat_knowledge_factory::<
        crate::tools::context::AgentContextHost,
    >()
    .await;
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn chat_knowledge_factory_restricted_catalog() {
    use std::sync::Arc;
    use tool_assembly::runtime::execution_environment_for_config;

    let tmp = TempDir::new().unwrap();
    let ctx = mcp_toolset_context(tmp.path());
    let turn = (*ctx.tool_use_context())
        .clone()
        .with_chat_knowledge_scope(vec![])
        .admit_knowledge_selection(Some(vec![]));
    let ctx = ctx.with_tool_use_context(turn.clone());
    let config = Arc::new(crate::app::agent::config::Config {
        workspace_dir: tmp.path().to_owned(),
        config_path: tmp.path().join("config.json"),
        ..Default::default()
    });
    let (tools, _) = execution_environment_for_config(&ctx, config.clone());
    let mut specs = tools.iter().map(|tool| tool.spec()).collect::<Vec<_>>();
    assert!(specs.iter().any(|spec| spec.id == "knowledge_import"));
    assert!(!specs.iter().any(|spec| spec.id == "knowledge_create"));
    let allowed = session_engine::helpers::allowed_tool_ids_for_request_from_specs(
        &specs,
        &json!({"allowed_tools":["knowledge_list","tool_search","batch"]}),
    );
    specs.retain(|spec| allowed.contains(&spec.id));
    let discovery = Arc::new(crate::tools::tool_search::ToolDiscoverySession::new(specs));
    assert!(discovery.authorizes("knowledge_list"));
    let ctx = ctx.with_tool_use_context(turn.with_tool_discovery(discovery.clone()));
    let (tools, context) = execution_environment_for_config(&ctx, config);
    assert!(tools.iter().any(|tool| tool.name() == "knowledge_list"));
    let search = tools.iter().find(|tool| tool.name() == "tool_search").unwrap();
    let result = crate::tools::context::scope_tool_use_context(
        context.clone(),
        search.execute(json!({"query":"knowledge_list,knowledge_import,knowledge_reindex"})),
    )
    .await
    .unwrap();
    let output: serde_json::Value = serde_json::from_str(&result.output).unwrap();
    assert_eq!(output["tools"].as_array().unwrap().len(), 1);
    assert_eq!(output["tools"][0]["id"], "knowledge_list");
    for id in ["knowledge_import", "knowledge_reindex"] {
        assert!(!discovery.authorizes(id));
        assert!(!tools.iter().any(|tool| tool.name() == id));
        assert!(
            tool_assembly::runtime::execute_tool_from_registry(
                &tools,
                id,
                json!({"name":"x"}),
                context.clone(),
            )
            .await
            .is_err()
        );
    }
}
