use tool_types::{Tool, ToolResult};
use config_agent::DelegateAgentConfig;
use async_trait::async_trait;
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::Arc;

const BLOCKED_DELEGATE_TOOL_IDS: [&str; 6] =
    ["AgentTool", "batch", "delegate", "subagent_manage", "subagent_spawn", "agent_tool"];

pub fn build_agentic_tools(
    parent_tools: &[Arc<dyn Tool>],
    agent_config: &DelegateAgentConfig,
) -> Vec<Box<dyn Tool>> {
    let allowed_tool_ids = agent_config
        .allowed_tools
        .iter()
        .map(|tool| tool.trim().to_lowercase())
        .filter(|tool| !tool.is_empty())
        .collect::<BTreeSet<_>>();


    parent_tools
        .iter()
        .filter_map(|tool| {
            let spec = tool.spec();
            let tool_id = spec.id.as_str();
            let blocked =
                std::iter::once(tool_id).chain(spec.aliases.iter().map(String::as_str)).any(|id| {
                    BLOCKED_DELEGATE_TOOL_IDS.iter().any(|blocked| id.eq_ignore_ascii_case(blocked))
                });
            let selected = config_tools::is_required_in_restricted_request(tool_id)
                || allowed_tool_ids.contains(&tool_id.to_lowercase())
                || spec
                    .aliases
                    .iter()
                    .any(|alias| allowed_tool_ids.contains(&alias.to_lowercase()));
            if blocked || !selected {
                return None;
            }
            Some(Box::new(DelegatedToolRef::new(tool.clone())) as Box<dyn Tool>)
        })
        .collect()
}

struct DelegatedToolRef {
    inner: Arc<dyn Tool>,
}

impl DelegatedToolRef {
    fn new(inner: Arc<dyn Tool>) -> Self {
        Self { inner }
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for DelegatedToolRef {
    fn name(&self) -> &str {
        self.inner.name()
    }

    fn description(&self) -> &str {
        self.inner.description()
    }

    fn parameters_schema(&self) -> Value {
        self.inner.parameters_schema()
    }

    async fn execute(&self, args: Value) -> anyhow::Result<ToolResult> {
        self.inner.execute(args).await
    }
}
