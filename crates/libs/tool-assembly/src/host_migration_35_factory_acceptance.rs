use agent_config::runtime_schema::{Config, BrowserConfig, DelegateAgentConfig};
use agent_security::SecurityPolicy;
use std::{sync::Arc, collections::HashMap};
use tempfile::TempDir;
fn test_config(tmp: &TempDir) -> Config {
    Config {
        workspace_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("vibewindow.json"),
        ..Config::default()
    }
}
pub fn all_tools_excludes_browser_when_disabled<H: crate::factory::FactoryHost>() {
    let tmp = TempDir::new().unwrap();
    let security = Arc::new(SecurityPolicy::default());

    let browser = BrowserConfig {
        enabled: false,
        allowed_domains: vec!["example.com".into()],
        session_name: None,
        ..BrowserConfig::default()
    };
    let http = agent_config::runtime_schema::HttpRequestConfig::default();
    let cfg = test_config(&tmp);

    let tools = crate::factory::all_tools::<H>(
        Arc::new(Config::default()),
        &security,
        &browser,
        &http,
        &agent_config::runtime_schema::WebFetchConfig::default(),
        tmp.path(),
        &HashMap::new(),
        None,
        &cfg,
        None,
    );
    let names: Vec<&str> = tools.iter().map(|t| t.name()).collect();
    assert!(!names.contains(&"browser_open"));
    assert!(names.contains(&"schedule"));
    assert!(names.contains(&"Config"));
    assert!(names.contains(&"Sleep"));
    assert!(!names.contains(&"model_routing_config"));
    assert!(!names.contains(&"proxy_config"));
}
pub fn all_tools_includes_browser_when_enabled<H: crate::factory::FactoryHost>() {
    let tmp = TempDir::new().unwrap();
    let security = Arc::new(SecurityPolicy::default());

    let browser = BrowserConfig {
        enabled: true,
        allowed_domains: vec!["example.com".into()],
        session_name: None,
        ..BrowserConfig::default()
    };
    let http = agent_config::runtime_schema::HttpRequestConfig::default();
    let cfg = test_config(&tmp);

    let tools = crate::factory::all_tools::<H>(
        Arc::new(Config::default()),
        &security,
        &browser,
        &http,
        &agent_config::runtime_schema::WebFetchConfig::default(),
        tmp.path(),
        &HashMap::new(),
        None,
        &cfg,
        None,
    );
    let names: Vec<&str> = tools.iter().map(|t| t.name()).collect();
    assert!(names.contains(&"browser_open"));
    assert!(names.contains(&"glob"));
    assert!(names.contains(&"grep"));
    assert!(!names.contains(&"process"));
    assert!(!names.contains(&"glob_search"));
    assert!(!names.contains(&"content_search"));
    assert!(!names.contains(&"model_routing_config"));
    assert!(!names.contains(&"proxy_config"));
    assert!(names.contains(&"Config"));
    assert!(names.contains(&"Sleep"));
}
pub fn default_tools_all_have_descriptions<H: crate::factory::FactoryHost>() {
    let security = Arc::new(SecurityPolicy::default());
    let tools = crate::factory::default_tools::<H>(security);
    for tool in &tools {
        assert!(!tool.description().is_empty(), "Tool {} has empty description", tool.name());
    }
}
pub fn default_tools_all_have_schemas<H: crate::factory::FactoryHost>() {
    let security = Arc::new(SecurityPolicy::default());
    let tools = crate::factory::default_tools::<H>(security);
    for tool in &tools {
        let schema = tool.parameters_schema();
        assert!(schema.is_object(), "Tool {} schema is not an object", tool.name());
        assert!(schema["properties"].is_object(), "Tool {} schema has no properties", tool.name());
    }
}
pub fn tool_spec_generation<H: crate::factory::FactoryHost>() {
    let security = Arc::new(SecurityPolicy::default());
    let tools = crate::factory::default_tools::<H>(security);
    for tool in &tools {
        let spec = tool.spec();
        let expected_id = if tool.name() == "shell" { "bash" } else { tool.name() };
        assert_eq!(spec.id, expected_id);
        assert_eq!(spec.description, tool.description());
        assert!(spec.input_schema.is_object());
    }
}
pub fn all_tools_includes_agent_tool_when_agents_configured<H: crate::factory::FactoryHost>() {

    let mut agents = HashMap::new();
    agents.insert(
        "researcher".to_string(),
        crate::host_migration_35_fixtures::agent("all", true),
    );

    let names = agent_factory_names::<H>(&agents, Some("delegate-test-credential"));
    assert!(names.iter().any(|name| name == "AgentTool"));
    assert!(!names.iter().any(|name| name == "delegate"));
}
pub fn all_tools_includes_default_agent_tool_when_no_agents<H: crate::factory::FactoryHost>() {

    let names = agent_factory_names::<H>(&HashMap::new(), None);
    assert!(names.iter().any(|name| name == "AgentTool"));
    assert!(!names.iter().any(|name| name == "delegate"));
}
pub fn all_tools_includes_default_agent_tool_when_only_primary_agents<H: crate::factory::FactoryHost>() {

    let mut agents = HashMap::new();
    agents.insert(
        "main".to_string(),
        crate::host_migration_35_fixtures::agent("primary", false),
    );

    let names = agent_factory_names::<H>(&agents, None);
    assert!(names.iter().any(|name| name == "AgentTool"));
    assert!(!names.iter().any(|name| name == "delegate"));
}
pub fn all_tools_registers_agent_tool_for_delegate_agents<H: crate::factory::FactoryHost>() {

    let mut agents = HashMap::new();
    agents.insert(
        "researcher".to_string(),
        crate::host_migration_35_fixtures::agent("all", true),
    );

    let names = agent_factory_names::<H>(&agents, Some("delegate-test-credential"));
    assert!(names.iter().any(|name| name == "AgentTool"));
    assert!(!names.iter().any(|name| name == "delegate"));
}
fn agent_factory_names<H: crate::factory::FactoryHost>(agents: &HashMap<String, DelegateAgentConfig>, credential: Option<&str>) -> Vec<String> {
    let tmp = TempDir::new().unwrap();
    let security = Arc::new(SecurityPolicy::default());
    let cfg = test_config(&tmp);
    crate::factory::all_tools::<H>(Arc::new(Config::default()), &security, &BrowserConfig::default(),
        &agent_config::runtime_schema::HttpRequestConfig::default(),
        &agent_config::runtime_schema::WebFetchConfig::default(), tmp.path(), agents, credential, &cfg, None)
        .iter().map(|tool| tool.name().to_string()).collect()
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn chat_knowledge_factory<H: crate::runtime::RuntimeHost>() {
    use crate::runtime::{ToolRuntimeContext, execution_environment_for_config};
    use serde_json::json;

    let tmp = TempDir::new().unwrap();
    let config = Arc::new(test_config(&tmp));
    let ctx = ToolRuntimeContext::<H>::new("knowledge", Some(tmp.path().display().to_string()));
    let build =
        |ctx: &ToolRuntimeContext<H>| execution_environment_for_config(ctx, config.clone()).0;
    let absent = |tools: &[Box<dyn crate::Tool>]| {
        assert!(!tools.iter().any(|tool| tool.name().starts_with("knowledge_")));
    };
    absent(&crate::factory::default_tools::<H>(Arc::new(SecurityPolicy::default())));
    absent(&build(&ctx));
    let turn = (*ctx.tool_use_context())
        .clone()
        .with_chat_knowledge_scope(vec![])
        .admit_knowledge_selection(Some(vec![]));
    absent(&build(&ctx.clone().with_tool_use_context(turn.clone().as_task_reply())));
    let child = turn.clone().for_child("child".into(), vec!["knowledge_import".into()]);
    absent(&build(&ctx.clone().with_tool_use_context(child)));
    let tools = build(&ctx.with_tool_use_context(turn));
    let catalog =
        crate::discovery::ToolDiscoveryCatalog::new(tools.iter().map(|tool| tool.spec()).collect());
    let cases = [
        ("knowledge_list", json!({"limit":1}), true),
        ("knowledge_documents", json!({"dataset_id":"d"}), true),
        ("knowledge_search", json!({"query":"test"}), true),
        ("knowledge_read", json!({"dataset_id":"d","document_id":"doc","chunk_id":"c"}), true),
        ("knowledge_import", json!({"dataset_id":"d","draft":"test"}), false),
        ("knowledge_status", json!({"job_id":"j"}), true),
        ("knowledge_reindex", json!({"dataset_id":"d"}), false),
    ];
    for (id, args, read_only) in cases {
        let mut matches = tools.iter().filter(|tool| tool.name() == id);
        let tool = matches.next().expect(id);
        assert!(matches.next().is_none(), "{id}");
        assert_eq!(tool.is_read_only(), read_only, "{id}");
        assert!(catalog.deferred_builtin_names().contains(&id), "{id}");
        let schema = tool.parameters_schema();
        assert_eq!(schema["additionalProperties"], false);
        for key in args.as_object().unwrap().keys() {
            assert!(schema["properties"].get(key.as_str()).is_some(), "{id}");
        }
        for key in schema["required"].as_array().unwrap() {
            assert!(args.get(key.as_str().unwrap()).is_some(), "{id}");
        }
        let input = crate::toolset::parse_tool_input(id, &args.to_string()).unwrap();
        // A cached tool must fail closed when called outside the admitted turn.
        assert!(!tool.execute(input).await.unwrap().success, "{id}");
    }
    assert!(!tools.iter().any(|tool| tool.name() == "knowledge_create"));
    let batch = tools.iter().find(|tool| tool.name() == "batch").unwrap();
    let result = batch
        .execute(json!({"tool_calls":[{"tool":"knowledge_import","args":{"dataset_id":"d","draft":"x"}}]}))
        .await
        .unwrap();
    assert!(result.output.contains("不在注册表中"));
}
