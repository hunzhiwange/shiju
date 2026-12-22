use config_agent::DelegateAgentConfig;
use tool_types::{Tool,ToolResult};
use async_trait::async_trait;
use serde_json::json;
use std::sync::Arc;
struct DelegateParityTool {
    name: &'static str,
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for DelegateParityTool {
    fn name(&self) -> &str {
        self.name
    }

    fn description(&self) -> &str {
        "delegate parity fixture"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({"type": "object"})
    }

    async fn execute(&self, _args: serde_json::Value) -> anyhow::Result<ToolResult> {
        Ok(ToolResult { success: true, output: self.name.to_string(), error: None })
    }
}

#[test]
fn delegate_tool_registration_and_legacy_adapter() {
    let parent_tools: Vec<Arc<dyn Tool>> = vec![
        Arc::new(DelegateParityTool { name: "file_read" }),
        Arc::new(DelegateParityTool { name: "shell" }),
        Arc::new(DelegateParityTool { name: "cron_add" }),
        Arc::new(DelegateParityTool { name: "skill" }),
        Arc::new(DelegateParityTool { name: "AgentTool" }),
    ];
    let defaults = vec!["file_read".to_string(), "skill".to_string()];
    let config = DelegateAgentConfig {
        allowed_tools: defaults.clone(),
        allowed_skills: vec!["review".to_string()],
        ..DelegateAgentConfig::default()
    };
    let legacy = crate::delegated_tools::build_agentic_tools(
        &parent_tools,
        &config,
    );
    let legacy_names = legacy.iter().map(|tool| tool.name()).collect::<Vec<_>>();
    assert_eq!(legacy_names, vec!["file_read", "shell", "skill"]);

    let skill = legacy.iter().find(|tool| tool.name() == "skill").expect("skill tool");
    assert!(skill.parameters_schema()["properties"].get("name").is_none());
}
