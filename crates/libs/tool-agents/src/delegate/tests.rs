use super::*;
use model_types::{ChatRequest, ChatResponse, Provider, ToolCall};
use crate::app::agent::security::{AutonomyLevel, SecurityPolicy};
use anyhow::anyhow;
use async_trait::async_trait;
use serde_json::{Value, json};

fn test_security() -> Arc<SecurityPolicy> {
    Arc::new(SecurityPolicy::default())
}

fn sample_agents() -> HashMap<String, DelegateAgentConfig> {
    let mut agents = HashMap::new();

    agents.insert(
        "researcher".to_string(),
        DelegateAgentConfig {
            runtime: Default::default(),
            recommended_prompts: Vec::new(),
            defaults: Default::default(),
            label: None,
            icon: None,
            description: None,
            builtin: false,
            mode: "all".to_string(),
            enabled: true,
            allow_as_subagent: false,
            max_parallel_subagents: 4,
            provider: "ollama".to_string(),
            model: "llama3".to_string(),
            force_model_selection: false,
            system_prompt: Some("You are a research assistant.".to_string()),
            top_p: None,
            identity_format: None,
            hidden: false,
            max_depth: 3,
            agentic: false,
            allowed_tools: Vec::new(),
            skill_policy: Default::default(),
            skill_prompt_injection_mode: None,
            allowed_skills: Vec::new(),
            options: HashMap::new(),
            permission: Value::Null,
            max_iterations: 10,
            max_history_messages: 100,
            parallel_tools: false,
            steps: None,
        },
    );

    agents.insert(
        "coder".to_string(),
        DelegateAgentConfig {
            runtime: Default::default(),
            recommended_prompts: Vec::new(),
            defaults: Default::default(),
            label: None,
            icon: None,
            description: None,
            builtin: false,
            mode: "all".to_string(),
            enabled: true,
            allow_as_subagent: false,
            max_parallel_subagents: 4,
            provider: "openrouter".to_string(),
            model: "anthropic/claude-sonnet-4-20250514".to_string(),
            force_model_selection: false,
            system_prompt: None,
            top_p: None,
            identity_format: None,
            hidden: false,
            max_depth: 2,
            agentic: false,
            allowed_tools: Vec::new(),
            skill_policy: Default::default(),
            skill_prompt_injection_mode: None,
            allowed_skills: Vec::new(),
            options: HashMap::new(),
            permission: Value::Null,
            max_iterations: 10,
            max_history_messages: 100,
            parallel_tools: false,
            steps: None,
        },
    );
    agents
}

#[derive(Default)]
struct EchoTool;

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for EchoTool {
    fn name(&self) -> &str {
        "echo_tool"
    }

    fn description(&self) -> &str {
        "Echoes the `value` argument."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "value": {"type": "string"}
            },
            "required": ["value"]
        })
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let value =
            args.get("value").and_then(serde_json::Value::as_str).unwrap_or_default().to_string();
        Ok(ToolResult { success: true, output: format!("echo:{value}"), error: None })
    }
}

struct OneToolThenFinalProvider;

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Provider for OneToolThenFinalProvider {
    async fn chat_with_system(
        &self,
        _system_prompt: Option<&str>,
        _message: &str,
        _model: &str,
        _temperature: f64,
    ) -> anyhow::Result<String> {
        Ok("unused".to_string())
    }

    async fn chat(
        &self,
        request: ChatRequest<'_>,
        _model: &str,
        _temperature: f64,
    ) -> anyhow::Result<ChatResponse> {
        let has_tool_message = request.messages.iter().any(|m| m.role == "tool");

        if has_tool_message {
            Ok(ChatResponse {
                text: Some("done".to_string()),
                tool_calls: Vec::new(),
                usage: None,
                reasoning_content: None,
            })
        } else {
            Ok(ChatResponse {
                text: None,
                tool_calls: vec![ToolCall {
                    kind: Default::default(),
                    namespace: None,
                    id: "call_1".to_string(),
                    name: "echo_tool".to_string(),
                    arguments: "{\"value\":\"ping\"}".to_string(),
                }],
                usage: None,
                reasoning_content: None,
            })
        }
    }
}

struct InfiniteToolCallProvider;

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Provider for InfiniteToolCallProvider {
    async fn chat_with_system(
        &self,
        _system_prompt: Option<&str>,
        _message: &str,
        _model: &str,
        _temperature: f64,
    ) -> anyhow::Result<String> {
        Ok("unused".to_string())
    }

    async fn chat(
        &self,
        _request: ChatRequest<'_>,
        _model: &str,
        _temperature: f64,
    ) -> anyhow::Result<ChatResponse> {
        Ok(ChatResponse {
            text: None,
            tool_calls: vec![ToolCall {
                kind: Default::default(),
                namespace: None,
                id: "loop".to_string(),
                name: "echo_tool".to_string(),
                arguments: "{\"value\":\"x\"}".to_string(),
            }],
            usage: None,
            reasoning_content: None,
        })
    }
}

struct FailingProvider;

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Provider for FailingProvider {
    async fn chat_with_system(
        &self,
        _system_prompt: Option<&str>,
        _message: &str,
        _model: &str,
        _temperature: f64,
    ) -> anyhow::Result<String> {
        Ok("unused".to_string())
    }

    async fn chat(
        &self,
        _request: ChatRequest<'_>,
        _model: &str,
        _temperature: f64,
    ) -> anyhow::Result<ChatResponse> {
        Err(anyhow!("provider boom"))
    }
}

fn agentic_config(allowed_tools: Vec<String>, max_iterations: usize) -> DelegateAgentConfig {
    DelegateAgentConfig {
        runtime: Default::default(),
        recommended_prompts: Vec::new(),
        defaults: Default::default(),
        label: None,
        icon: None,
        description: None,
        builtin: false,
        mode: "all".to_string(),
        enabled: true,
        allow_as_subagent: false,
        max_parallel_subagents: 4,
        provider: "openrouter".to_string(),
        model: "model-test".to_string(),
        force_model_selection: false,
        system_prompt: Some("You are agentic.".to_string()),
        top_p: None,
        identity_format: None,
        hidden: false,
        max_depth: 3,
        agentic: true,
        allowed_tools,
        skill_policy: Default::default(),
        skill_prompt_injection_mode: None,
        allowed_skills: Vec::new(),
        options: HashMap::new(),
        permission: Value::Null,
        max_iterations,
        max_history_messages: 100,
        parallel_tools: false,
        steps: None,
    }
}

#[test]
fn name_and_schema() {
    let tool = DelegateTool::new(sample_agents(), None, test_security());
    assert_eq!(tool.name(), "delegate");

    let schema = tool.parameters_schema();
    assert!(schema["properties"]["agent"].is_object());
    assert!(schema["properties"]["prompt"].is_object());
    assert!(schema["properties"]["context"].is_object());

    let required = schema["required"].as_array().unwrap();
    assert!(required.contains(&json!("agent")));
    assert!(required.contains(&json!("prompt")));

    assert_eq!(schema["additionalProperties"], json!(false));

    assert_eq!(schema["properties"]["agent"]["minLength"], json!(1));
    assert_eq!(schema["properties"]["prompt"]["minLength"], json!(1));
}

#[test]
fn description_not_empty() {
    let tool = DelegateTool::new(sample_agents(), None, test_security());
    assert!(!tool.description().is_empty());
}

#[test]
fn schema_lists_agent_names() {
    let tool = DelegateTool::new(sample_agents(), None, test_security());
    let schema = tool.parameters_schema();
    let desc = schema["properties"]["agent"]["description"].as_str().unwrap();
    assert!(desc.contains("researcher") || desc.contains("coder"));
}

#[tokio::test]
async fn missing_agent_param() {
    let tool = DelegateTool::new(sample_agents(), None, test_security());
    let result = tool.execute(json!({"prompt": "test"})).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn missing_prompt_param() {
    let tool = DelegateTool::new(sample_agents(), None, test_security());
    let result = tool.execute(json!({"agent": "researcher"})).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn unknown_agent_returns_error() {
    let tool = DelegateTool::new(sample_agents(), None, test_security());
    let result = tool.execute(json!({"agent": "nonexistent", "prompt": "test"})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap().contains("Unknown agent"));
}

#[tokio::test]
async fn depth_limit_enforced() {
    let tool = DelegateTool::with_depth(sample_agents(), None, test_security(), 3);
    let result = tool.execute(json!({"agent": "researcher", "prompt": "test"})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap().contains("depth limit"));
}

#[tokio::test]
async fn depth_limit_per_agent() {
    let tool = DelegateTool::with_depth(sample_agents(), None, test_security(), 2);
    let result = tool.execute(json!({"agent": "coder", "prompt": "test"})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap().contains("depth limit"));
}

#[test]
fn empty_agents_schema() {
    let tool = DelegateTool::new(HashMap::new(), None, test_security());
    let schema = tool.parameters_schema();
    let desc = schema["properties"]["agent"]["description"].as_str().unwrap();
    assert!(desc.contains("none configured"));
}

#[tokio::test]
async fn invalid_provider_returns_error() {
    let mut agents = HashMap::new();
    agents.insert(
        "broken".to_string(),
        DelegateAgentConfig {
            runtime: Default::default(),
            recommended_prompts: Vec::new(),
            defaults: Default::default(),
            label: None,
            icon: None,
            description: None,
            builtin: false,
            mode: "all".to_string(),
            enabled: true,
            allow_as_subagent: false,
            max_parallel_subagents: 4,
            provider: "totally-invalid-provider".to_string(),
            model: "model".to_string(),
            force_model_selection: false,
            system_prompt: None,
            top_p: None,
            identity_format: None,
            hidden: false,
            max_depth: 3,
            agentic: false,
            allowed_tools: Vec::new(),
            skill_policy: Default::default(),
            skill_prompt_injection_mode: None,
            allowed_skills: Vec::new(),
            options: HashMap::new(),
            permission: Value::Null,
            max_iterations: 10,
            max_history_messages: 100,
            parallel_tools: false,
            steps: None,
        },
    );
    let tool = DelegateTool::new(agents, None, test_security());
    let result = tool.execute(json!({"agent": "broken", "prompt": "test"})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap().contains("Failed to create provider"));
}

#[tokio::test]
async fn blank_agent_rejected() {
    let tool = DelegateTool::new(sample_agents(), None, test_security());
    let result = tool.execute(json!({"agent": "  ", "prompt": "test"})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap().contains("must not be empty"));
}

#[tokio::test]
async fn blank_prompt_rejected() {
    let tool = DelegateTool::new(sample_agents(), None, test_security());
    let result = tool.execute(json!({"agent": "researcher", "prompt": "  \t  "})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap().contains("must not be empty"));
}

#[tokio::test]
async fn whitespace_agent_name_trimmed_and_found() {
    let tool = DelegateTool::new(sample_agents(), None, test_security());
    let result = tool.execute(json!({"agent": " researcher ", "prompt": "test"})).await.unwrap();
    assert!(
        result.error.is_none() || !result.error.as_deref().unwrap_or("").contains("Unknown agent")
    );
}

#[tokio::test]
async fn delegation_blocked_in_readonly_mode() {
    let readonly =
        Arc::new(SecurityPolicy { autonomy: AutonomyLevel::ReadOnly, ..SecurityPolicy::default() });
    let tool = DelegateTool::new(sample_agents(), None, readonly);
    let result = tool.execute(json!({"agent": "researcher", "prompt": "test"})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.as_deref().unwrap_or("").contains("read-only mode"));
}

#[tokio::test]
async fn delegate_context_is_prepended_to_prompt() {
    let mut agents = HashMap::new();
    agents.insert(
        "tester".to_string(),
        DelegateAgentConfig {
            runtime: Default::default(),
            recommended_prompts: Vec::new(),
            defaults: Default::default(),
            label: None,
            icon: None,
            description: None,
            builtin: false,
            mode: "all".to_string(),
            enabled: true,
            allow_as_subagent: false,
            max_parallel_subagents: 4,
            provider: "invalid-for-test".to_string(),
            model: "test-model".to_string(),
            force_model_selection: false,
            system_prompt: None,
            top_p: None,
            identity_format: None,
            hidden: false,
            max_depth: 3,
            agentic: false,
            allowed_tools: Vec::new(),
            skill_policy: Default::default(),
            skill_prompt_injection_mode: None,
            allowed_skills: Vec::new(),
            options: HashMap::new(),
            permission: Value::Null,
            max_iterations: 10,
            max_history_messages: 100,
            parallel_tools: false,
            steps: None,
        },
    );
    let tool = DelegateTool::new(agents, None, test_security());
    let result = tool
        .execute(json!({
            "agent": "tester",
            "prompt": "do something",
            "context": "some context data"
        }))
        .await
        .unwrap();

    assert!(!result.success);
    assert!(result.error.as_deref().unwrap_or("").contains("Failed to create provider"));
}

#[tokio::test]
async fn delegate_empty_context_omits_prefix() {
    let mut agents = HashMap::new();
    agents.insert(
        "tester".to_string(),
        DelegateAgentConfig {
            runtime: Default::default(),
            recommended_prompts: Vec::new(),
            defaults: Default::default(),
            label: None,
            icon: None,
            description: None,
            builtin: false,
            mode: "all".to_string(),
            enabled: true,
            allow_as_subagent: false,
            max_parallel_subagents: 4,
            provider: "invalid-for-test".to_string(),
            model: "test-model".to_string(),
            force_model_selection: false,
            system_prompt: None,
            top_p: None,
            identity_format: None,
            hidden: false,
            max_depth: 3,
            agentic: false,
            allowed_tools: Vec::new(),
            skill_policy: Default::default(),
            skill_prompt_injection_mode: None,
            allowed_skills: Vec::new(),
            options: HashMap::new(),
            permission: Value::Null,
            max_iterations: 10,
            max_history_messages: 100,
            parallel_tools: false,
            steps: None,
        },
    );
    let tool = DelegateTool::new(agents, None, test_security());
    let result = tool
        .execute(json!({
            "agent": "tester",
            "prompt": "do something",
            "context": ""
        }))
        .await
        .unwrap();

    assert!(!result.success);
    assert!(result.error.as_deref().unwrap_or("").contains("Failed to create provider"));
}

#[test]
fn delegate_depth_construction() {
    let tool = DelegateTool::with_depth(sample_agents(), None, test_security(), 5);
    assert_eq!(tool.depth(), 5);
}

#[test]
fn delegate_merges_skill_and_agent_sections_in_order() {
    let tool = DelegateTool::new(sample_agents(), None, test_security())
        .with_skill_contexts(HashMap::from([(
            "researcher".to_string(),
            "skill instructions".to_string(),
        )]));

    assert_eq!(
        tool.merged_system_prompt("researcher", Some("  agent prompt  ")).as_deref(),
        Some("skill instructions\n\nagent prompt")
    );
}

#[test]
fn delegate_builders_store_multimodal_config() {
    let multimodal = crate::app::agent::config::MultimodalConfig {
        max_images: 7,
        max_image_size_mb: 9,
        allow_remote_fetch: true,
        ..Default::default()
    };
    let tool = DelegateTool::new(sample_agents(), None, test_security())
        .with_multimodal_config(multimodal);

    assert_eq!(tool.multimodal_config().max_images, 7);
    assert_eq!(tool.multimodal_config().max_image_size_mb, 9);
    assert!(tool.multimodal_config().allow_remote_fetch);
}

#[tokio::test]
async fn delegate_no_agents_configured() {
    let tool = DelegateTool::new(HashMap::new(), None, test_security());
    let result = tool.execute(json!({"agent": "any", "prompt": "test"})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap().contains("none configured"));
}

#[tokio::test]
async fn agentic_mode_empty_default_tools_fails_only_when_no_tools_are_available() {
    let mut agents = HashMap::new();
    agents.insert("agentic".to_string(), agentic_config(Vec::new(), 10));

    let tool = DelegateTool::new(agents, None, test_security());
    let result = tool.execute(json!({"agent": "agentic", "prompt": "test"})).await.unwrap();

    assert!(!result.success);
    assert!(result.error.as_deref().unwrap_or("").contains("no executable tools"));
}

#[tokio::test]
async fn agentic_mode_rejects_unmatched_allowed_tools() {
    let mut agents = HashMap::new();
    agents.insert("agentic".to_string(), agentic_config(vec!["missing_tool".to_string()], 10));

    let tool = DelegateTool::new(agents, None, test_security())
        .with_parent_tools(Arc::new(vec![Arc::new(EchoTool)]));
    let result = tool.execute(json!({"agent": "agentic", "prompt": "test"})).await.unwrap();

    assert!(!result.success);
    assert!(result.error.as_deref().unwrap_or("").contains("no executable tools"));
}

#[tokio::test]
async fn execute_agentic_runs_tool_call_loop_with_filtered_tools() {
    let config = agentic_config(vec!["echo_tool".to_string()], 10);

    let tool =
        DelegateTool::new(HashMap::new(), None, test_security()).with_parent_tools(Arc::new(vec![
            Arc::new(EchoTool),
            Arc::new(DelegateTool::new(HashMap::new(), None, test_security())),
        ]));

    let provider = OneToolThenFinalProvider;
    let result =
        tool.execute_agentic("agentic", &config, &provider, None, "run", 0.2).await.unwrap();

    assert!(result.success);
    assert!(result.output.contains("(openrouter/model-test, agentic)"));
    assert!(result.output.contains("done"));
}

#[tokio::test]
async fn execute_agentic_excludes_delegate_even_if_allowlisted() {
    let config = agentic_config(vec!["delegate".to_string()], 10);

    let tool =
        DelegateTool::new(HashMap::new(), None, test_security()).with_parent_tools(Arc::new(vec![
            Arc::new(DelegateTool::new(HashMap::new(), None, test_security())),
        ]));

    let provider = OneToolThenFinalProvider;
    let result =
        tool.execute_agentic("agentic", &config, &provider, None, "run", 0.2).await.unwrap();

    assert!(!result.success);
    assert!(result.error.as_deref().unwrap_or("").contains("no executable tools"));
}

#[tokio::test]
async fn execute_agentic_respects_max_iterations() {
    let config = agentic_config(vec!["echo_tool".to_string()], 2);
    let tool = DelegateTool::new(HashMap::new(), None, test_security())
        .with_parent_tools(Arc::new(vec![Arc::new(EchoTool)]));

    let provider = InfiniteToolCallProvider;
    let result =
        tool.execute_agentic("agentic", &config, &provider, None, "run", 0.2).await.unwrap();

    assert!(!result.success);
    assert!(result.error.as_deref().unwrap_or("").contains("maximum tool iterations (2)"));
}

#[tokio::test]
async fn execute_agentic_propagates_provider_errors() {
    let config = agentic_config(vec!["echo_tool".to_string()], 10);
    let tool = DelegateTool::new(HashMap::new(), None, test_security())
        .with_parent_tools(Arc::new(vec![Arc::new(EchoTool)]));

    let provider = FailingProvider;
    let result =
        tool.execute_agentic("agentic", &config, &provider, None, "run", 0.2).await.unwrap();

    assert!(!result.success);
    assert!(result.error.as_deref().unwrap_or("").contains("provider boom"));
}
