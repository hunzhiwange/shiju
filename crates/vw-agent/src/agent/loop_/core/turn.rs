use crate::app::agent::approval::ApprovalManager;
use crate::app::agent::hooks::HookRunner;
use crate::app::agent::observability::Observer;
use crate::app::agent::security::SecurityPolicy;
use crate::app::agent::tools::Tool;
use anyhow::Result;
use model_types::{ChatMessage, Provider};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

use super::super::approval::NonCliApprovalContext;

#[cfg(test)]
#[path = "turn_tests.rs"]
mod turn_tests;

#[allow(clippy::too_many_arguments)]
pub(crate) async fn agent_turn(
    provider: &dyn Provider,
    history: &mut Vec<ChatMessage>,
    tools_registry: &[Box<dyn Tool>],
    observer: &dyn Observer,
    provider_name: &str,
    model: &str,
    temperature: f64,
    silent: bool,
    multimodal_config: &crate::app::agent::config::MultimodalConfig,
    max_iterations: usize,
    hooks: Option<Arc<HookRunner>>,
    skills: Option<&mut super::skills::CoreSkillSession>,
) -> Result<String> {
    agent_loop::core::turn::agent_turn::<super::skills::NativeCoreSkillHost, _, _>(
        &super::tool_loop::services(),
        provider,
        history,
        tools_registry,
        observer,
        provider_name,
        model,
        temperature,
        silent,
        multimodal_config,
        max_iterations,
        hooks,
        skills,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_tool_call_loop_with_non_cli_approval_context(
    provider: &dyn Provider,
    history: &mut Vec<ChatMessage>,
    tools_registry: &[Box<dyn Tool>],
    observer: &dyn Observer,
    provider_name: &str,
    model: &str,
    temperature: f64,
    silent: bool,
    approval: Option<Arc<ApprovalManager>>,
    channel_name: &str,
    non_cli_approval_context: Option<NonCliApprovalContext>,
    multimodal_config: &crate::app::agent::config::MultimodalConfig,
    max_iterations: usize,
    cancellation_token: Option<CancellationToken>,
    on_delta: Option<tokio::sync::mpsc::Sender<String>>,
    hooks: Option<Arc<HookRunner>>,
    security: Option<Arc<SecurityPolicy>>,
    excluded_tools: &[String],
) -> Result<String> {
    agent_loop::core::turn::run_tool_call_loop_with_non_cli_approval_context::<
        super::skills::NativeCoreSkillHost,
        _,
        _,
    >(
        &super::tool_loop::services(),
        provider,
        history,
        tools_registry,
        observer,
        provider_name,
        model,
        temperature,
        silent,
        approval,
        channel_name,
        non_cli_approval_context,
        multimodal_config,
        max_iterations,
        cancellation_token,
        on_delta,
        hooks,
        security,
        excluded_tools,
    )
    .await
}
