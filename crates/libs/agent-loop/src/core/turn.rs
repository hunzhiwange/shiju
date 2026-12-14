use std::{cell::Cell, future::Future, sync::Arc};
use anyhow::Result;
use model_types::{Provider, ChatMessage};
use tool_types::Tool;
use agent_observability::Observer;
use agent_hooks::HookRunner;
use agent_approval::ApprovalManager;
use agent_security::SecurityPolicy;
use tokio_util::sync::CancellationToken;
use crate::approval::{NonCliApprovalContext, TOOL_LOOP_NON_CLI_APPROVAL_CONTEXT};

tokio::task_local! { static TURN_REPLAY_BLOCKED: Cell<bool>; }

pub async fn track_replay_safety(
    turn: impl Future<Output = Result<String>>,
) -> (Result<String>, bool) {
    TURN_REPLAY_BLOCKED
        .scope(Cell::new(false), async {
            let result = turn.await;
            (result, TURN_REPLAY_BLOCKED.with(Cell::get))
        })
        .await
}

pub(super) fn block_turn_replay() {
    let _ = TURN_REPLAY_BLOCKED.try_with(|blocked| blocked.set(true));
}

#[allow(clippy::too_many_arguments)]
pub async fn agent_turn<H, C, T>(
    services: &super::tool_loop::LoopServices<C, T>,
    provider: &dyn Provider,
    history: &mut Vec<ChatMessage>,
    tools_registry: &[Box<dyn Tool>],
    observer: &dyn Observer,
    provider_name: &str,
    model: &str,
    temperature: f64,
    silent: bool,
    multimodal_config: &config_tools::MultimodalConfig,
    max_iterations: usize,
    hooks: Option<Arc<HookRunner>>,
    skills: Option<&mut super::skills::CoreSkillSession<H>>,
) -> Result<String>
where
    H: super::skills::CoreSkillHost<Context = C>,
    C: tool_context::host::ContextHost<
        ApprovalManager = agent_approval::ApprovalManager,
        HookRunner = HookRunner, SecurityPolicy = agent_security::SecurityPolicy,
        AsyncHooks = plugin_hooks::hook_async::AsyncHooks,
        ToolCatalog = tool_assembly::catalog::ToolCatalog,
        ToolCatalogSnapshot = tool_assembly::catalog::ToolCatalogSnapshot,
        ImageAssetId = agent_multimodal::assets::ImageAssetId,
        ImageAssetScope = agent_multimodal::assets::ImageAssetScope,
    >,
{
    let cancellation = tool_context::context::current_tool_use_context::<C>()
        .and_then(|context| context.abort_token().cloned());
    super::tool_loop::run_tool_call_loop_with_skills(
        services,
        provider,
        history,
        tools_registry,
        observer,
        provider_name,
        model,
        temperature,
        silent,
        None,
        "channel",
        multimodal_config,
        max_iterations,
        cancellation,
        None,
        hooks,
        None,
        &[],
        skills,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn run_tool_call_loop_with_non_cli_approval_context<H, C, T>(
    services: &super::tool_loop::LoopServices<C, T>,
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
    multimodal_config: &config_tools::MultimodalConfig,
    max_iterations: usize,
    cancellation_token: Option<CancellationToken>,
    on_delta: Option<tokio::sync::mpsc::Sender<String>>,
    hooks: Option<Arc<HookRunner>>,
    security: Option<Arc<SecurityPolicy>>,
    excluded_tools: &[String],
) -> Result<String>
where
    H: super::skills::CoreSkillHost<Context = C>,
    C: tool_context::host::ContextHost<
        ApprovalManager = agent_approval::ApprovalManager,
        HookRunner = HookRunner, SecurityPolicy = agent_security::SecurityPolicy,
        AsyncHooks = plugin_hooks::hook_async::AsyncHooks,
        ToolCatalog = tool_assembly::catalog::ToolCatalog,
        ToolCatalogSnapshot = tool_assembly::catalog::ToolCatalogSnapshot,
        ImageAssetId = agent_multimodal::assets::ImageAssetId,
        ImageAssetScope = agent_multimodal::assets::ImageAssetScope,
    >,
{
    TOOL_LOOP_NON_CLI_APPROVAL_CONTEXT
        .scope(
            non_cli_approval_context,
            run_tool_call_loop::<H, _, _>(
                services,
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
                multimodal_config,
                max_iterations,
                cancellation_token,
                on_delta,
                hooks,
                security,
                excluded_tools,
            ),
        )
        .await
}

#[allow(clippy::too_many_arguments)]
async fn run_tool_call_loop<H, C, T>(
    services: &super::tool_loop::LoopServices<C, T>,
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
    multimodal_config: &config_tools::MultimodalConfig,
    max_iterations: usize,
    cancellation_token: Option<CancellationToken>,
    on_delta: Option<tokio::sync::mpsc::Sender<String>>,
    hooks: Option<Arc<HookRunner>>,
    security: Option<Arc<SecurityPolicy>>,
    excluded_tools: &[String],
) -> Result<String>
where
    H: super::skills::CoreSkillHost<Context = C>,
    C: tool_context::host::ContextHost<
        ApprovalManager = agent_approval::ApprovalManager,
        HookRunner = HookRunner, SecurityPolicy = agent_security::SecurityPolicy,
        AsyncHooks = plugin_hooks::hook_async::AsyncHooks,
        ToolCatalog = tool_assembly::catalog::ToolCatalog,
        ToolCatalogSnapshot = tool_assembly::catalog::ToolCatalogSnapshot,
        ImageAssetId = agent_multimodal::assets::ImageAssetId,
        ImageAssetScope = agent_multimodal::assets::ImageAssetScope,
    >,
{
    super::tool_loop::run_tool_call_loop_with_skills::<H, _, _>(
        services,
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
        multimodal_config,
        max_iterations,
        cancellation_token,
        on_delta,
        hooks,
        security,
        excluded_tools,
        None,
    )
    .await
}
