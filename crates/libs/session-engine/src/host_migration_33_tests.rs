use crate::delegated_tools::build_agentic_tools;
use tool_types::Tool;
use std::sync::Arc;
use tool_types::ToolResult;
use async_trait::async_trait;
use serde_json::{Value, json};
use config_agent::DelegateAgentConfig;

fn delegated_config(
    allowed_tools: &[&str],
    allowed_skills: &[&str],
) -> DelegateAgentConfig {
    DelegateAgentConfig {
        allowed_tools: allowed_tools.iter().map(ToString::to_string).collect(),
        allowed_skills: allowed_skills.iter().map(ToString::to_string).collect(),
        ..DelegateAgentConfig::default()
    }
}

struct NamedTool {
    name: &'static str,
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for NamedTool {
    fn name(&self) -> &str {
        self.name
    }

    fn description(&self) -> &str {
        "test tool"
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string" }
            }
        })
    }

    async fn execute(&self, _args: Value) -> anyhow::Result<ToolResult> {
        Ok(ToolResult { success: true, output: self.name.to_string(), error: None })
    }
}

#[test]
fn build_agentic_tools_blocks_batch_even_when_selected() {
    let parent_tools: Vec<Arc<dyn Tool>> = vec![Arc::new(NamedTool { name: "batch" })];
    let config = delegated_config(&["batch"], &[]);
    let tools = build_agentic_tools(&parent_tools, &config);

    assert!(tools.is_empty());
}

#[test]
fn build_agentic_tools_empty_selection_keeps_builtin_and_blocks_recursive_tool() {
    let parent_tools: Vec<Arc<dyn Tool>> =
        vec![Arc::new(NamedTool { name: "file_read" }), Arc::new(NamedTool { name: "AgentTool" })];

    let tools = build_agentic_tools(&parent_tools, &DelegateAgentConfig::default());

    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name(), "file_read");
}

#[test]
fn build_agentic_tools_matches_tool_aliases() {
    let parent_tools: Vec<Arc<dyn Tool>> = vec![Arc::new(NamedTool { name: "file_write" })];
    let config = delegated_config(&["write"], &[]);
    let tools = build_agentic_tools(&parent_tools, &config);

    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name(), "file_write");
}

#[test]
fn registered_skill_tool_is_available_without_defaults() {
    let parent_tools: Vec<Arc<dyn Tool>> = vec![Arc::new(NamedTool { name: "skill" })];
    let config = delegated_config(&["skill"], &[]);
    let tools = build_agentic_tools(&parent_tools, &config);

    assert_eq!(tools.len(), 1);
}

#[tokio::test]
async fn delegated_tool_ref_forwards_contract_and_execution() {
    let parent_tools: Vec<Arc<dyn Tool>> = vec![Arc::new(NamedTool { name: "file_write" })];
    let config = delegated_config(&[" ", " write "], &[]);
    let tools = build_agentic_tools(&parent_tools, &config);

    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name(), "file_write");
    assert_eq!(tools[0].description(), "test tool");
    assert_eq!(tools[0].parameters_schema()["properties"]["name"]["type"], json!("string"));

    let result = tools[0].execute(json!({"ignored": true})).await.unwrap();
    assert!(result.success);
    assert_eq!(result.output, "file_write");
}

#[test]
fn delegated_tools_keep_command_lifecycle_without_restoring_optional_capabilities() {
    let ids = ["bash", "bash_wait", "bash_cancel", "pdf_read", "cron_add", "Browser"];
    let parent_tools: Vec<Arc<dyn Tool>> =
        ids.iter().map(|name| Arc::new(NamedTool { name }) as Arc<dyn Tool>).collect();
    let tools = build_agentic_tools(&parent_tools, &DelegateAgentConfig::default());
    assert_eq!(
        tools.iter().map(|tool| tool.name()).collect::<Vec<_>>(),
        ["bash", "bash_wait", "bash_cancel"]
    );
    let config = delegated_config(&["pdf_read"], &[]);
    let tools = build_agentic_tools(&parent_tools, &config);
    assert!(tools.iter().any(|tool| tool.name() == "pdf_read"));
    assert!(!tools.iter().any(|tool| tool.name() == "cron_add"));
}
