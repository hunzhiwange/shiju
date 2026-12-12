use crate::ports::DelegateHost;
use tool_types::ToolResult;
use super::support::NoopObserver;
use super::{DELEGATE_AGENTIC_TIMEOUT_SECS, DelegateTool};
use config_agent::DelegateAgentConfig;
use model_types::{ChatMessage, Provider};
use tool_context::context::current_tool_use_context;
use std::time::Duration;

#[doc(hidden)]
pub async fn execute_agentic<H: DelegateHost>(
    tool: &DelegateTool<H>,
    agent_name: &str,
    agent_config: &DelegateAgentConfig,
    provider: &dyn Provider,
    system_prompt: Option<&str>,
    full_prompt: &str,
    temperature: f64,
) -> anyhow::Result<ToolResult> {
    let trusted_user_selected_skills = current_tool_use_context::<H::Context>()
        .map(|context| context.trusted_user_selected_skills().iter().cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    let sub_tools = H::tools(
        &tool.parent_tools,
        agent_config,
        &trusted_user_selected_skills,
    );

    if sub_tools.is_empty() {
        return Ok(ToolResult {
            success: false,
            output: String::new(),
            error: Some(format!(
                "Agent '{agent_name}' has no executable tools after applying its capability policy ({})",
                agent_config.allowed_tools.join(", ")
            )),
        });
    }

    let mut history = Vec::new();
    if let Some(system_prompt) = system_prompt {
        history.push(ChatMessage::system(system_prompt.to_string()));
    }
    history.push(ChatMessage::user(full_prompt.to_string()));

    let noop_observer = NoopObserver;
    let result = tokio::time::timeout(
        Duration::from_secs(DELEGATE_AGENTIC_TIMEOUT_SECS),
        H::run_loop(
            provider,
            &mut history,
            &sub_tools,
            &noop_observer,
            &agent_config.provider,
            &agent_config.model,
            temperature,
            &tool.multimodal_config,
            agent_config.max_iterations,
            tool.security.clone(),
        ),
    )
    .await;

    match result {
        Ok(Ok(response)) => {
            let rendered =
                if response.trim().is_empty() { "[Empty response]".to_string() } else { response };

            Ok(ToolResult {
                success: true,
                output: format!(
                    "[Agent '{agent_name}' ({provider}/{model}, agentic)]\n{rendered}",
                    provider = agent_config.provider,
                    model = agent_config.model
                ),
                error: None,
            })
        }
        Ok(Err(error)) => Ok(ToolResult {
            success: false,
            output: String::new(),
            error: Some(format!("Agent '{agent_name}' failed: {error}")),
        }),
        Err(_) => Ok(ToolResult {
            success: false,
            output: String::new(),
            error: Some(format!(
                "Agent '{agent_name}' timed out after {DELEGATE_AGENTIC_TIMEOUT_SECS}s"
            )),
        }),
    }
}
