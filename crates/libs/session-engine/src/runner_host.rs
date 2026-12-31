use crate::{
    processor_events::StreamEvent,
    runner::Request,
    runner_types::{ResolvedRequestModel, ToolSessionState},
};
use agent_config::runtime_schema::Config;
use agent_skills::Skill;
use serde_json::Value;
use std::{collections::HashMap, path::Path, sync::Arc};
use tool_assembly::runtime::{RuntimeHost, ToolRuntimeContext};
use tool_catalog::catalog::{ToolCatalog, ToolCatalogSnapshot};
use tool_context::context::ToolUseContext;

pub trait RunnerPrompt {
    fn content(&self) -> &str;
    fn visible_instruction_paths(&self) -> &[String];
    fn instruction_context(&self) -> &[session_instructions::Resolved];
    fn runtime_parts(&self, primary: Option<&str>, last: bool) -> Vec<String>;
}

pub trait RunnerHost:
    Sized
    + crate::runner_protocol::RunnerCheckpointHost
    + crate::compaction_summary::SummaryHost
    + crate::helpers::HelperHost
    + crate::artifacts::ArtifactHost
{
    type CtxHost: RuntimeHost<
            InvokedSkillRecord = agent_skills::invoked::InvokedSkillRecord,
            ToolCatalog = ToolCatalog,
            ToolCatalogSnapshot = ToolCatalogSnapshot,
            ImageAssetScope = agent_multimodal::assets::ImageAssetScope,
        > + crate::tools_exec::ToolExecutionHost;
    type Admission;
    type ImageExtractor: agent_multimodal::ocr::ImageTextExtractor;
    fn image_extractor() -> Self::ImageExtractor;
    type Prompt: RunnerPrompt;
    type Connections;
    type Stream: crate::llm_runner::LlmStreamHost;
    type Prefetch: crate::prefetch::PrefetchHost<
            Context = ToolRuntimeContext<Self::CtxHost>,
            State = ToolSessionState,
        >;
    fn config() -> anyhow::Result<Config>;
    fn apply_binding(session: &str, config: &mut Config) -> anyhow::Result<()>;
    fn native_defaults(
        config: &Config,
        key: &str,
        model: Option<&str>,
        workspace: &Path,
    ) -> anyhow::Result<Option<crate::capability_policy::NativeAgentDefaults>>;
    fn providers(
        requested_provider: Option<&str>,
    ) -> Result<HashMap<String, model_types::Info>, String>;
    fn resolve_execution_model(
        provider_id: &str,
        model_id: &str,
    ) -> Result<Option<model_types::Model>, String> {
        let providers = Self::providers(Some(provider_id))?;
        Ok(providers
            .get(provider_id)
            .and_then(|info| {
                info.models
                    .get(model_id)
                    .or_else(|| info.models.values().find(|model| model.id == model_id))
            })
            .filter(|model| !Self::is_acp_model(model))
            .cloned())
    }
    fn resolve_bare_execution_model(model_id: &str) -> Result<Vec<model_types::Model>, String> {
        let providers = Self::providers(None)?;
        Ok(providers
            .values()
            .flat_map(|info| info.models.values())
            .filter(|model| model.id == model_id && !Self::is_acp_model(model))
            .cloned()
            .collect())
    }
    fn default_model() -> Result<String, String>;
    fn acp_model_source(
        options: &Value,
    ) -> Result<vw_api_acp_model::acp_model_source::AcpModelSource, String>;
    fn is_acp_model(model: &model_types::Model) -> bool;
    fn message_id() -> Result<String, String>;
    fn restore_context(session: &str, source: &[Value]) -> Result<Vec<Value>, String>;
    fn admit_context(
        req: &Request<Self>,
        config: &Config,
        defaults: Option<crate::capability_policy::NativeAgentDefaults>,
        selected: &ResolvedRequestModel,
        workspace: &Path,
        sink: &mut (impl FnMut(StreamEvent) -> bool + Send),
    ) -> Option<(ToolRuntimeContext<Self::CtxHost>, Self::Admission)>;
    fn load_skills(
        workspace: &Path,
        config: &Config,
        sources: &<Self::CtxHost as tool_context::host::ContextHost>::SessionSkillSources,
        strict: bool,
    ) -> anyhow::Result<Vec<Skill>>;
    #[cfg(not(target_arch = "wasm32"))]
    fn accessible_skills(
        skills: Vec<Skill>,
        context: Option<&ToolUseContext<Self::CtxHost>>,
    ) -> Vec<Skill>;

    #[cfg(not(target_arch = "wasm32"))]
    fn run_bound_command(
        req: &Request<Self>,
        ctx: &ToolRuntimeContext<Self::CtxHost>,
        sink: &mut (impl FnMut(StreamEvent) -> bool + Send),
    ) -> bool;
    fn execution_tools(ctx: &ToolRuntimeContext<Self::CtxHost>) -> Vec<Box<dyn tool_types::Tool>>;
    fn tool_specs(ctx: &ToolRuntimeContext<Self::CtxHost>) -> Vec<tool_types::ToolSpec>;
    fn mcp_connections(ctx: &ToolRuntimeContext<Self::CtxHost>) -> Self::Connections;
    fn refresh_catalog(
        connections: &Self::Connections,
        catalog: &Arc<ToolCatalog>,
    ) -> anyhow::Result<()>;
    #[cfg(not(target_arch = "wasm32"))]
    fn request_catalog(
        context: &Arc<ToolUseContext<Self::CtxHost>>,
        snapshot: Arc<ToolCatalogSnapshot>,
    ) -> anyhow::Result<Arc<ToolCatalogSnapshot>>;
    fn new_discovery(
        specs: Vec<tool_types::ToolSpec>,
    ) -> <Self::CtxHost as tool_context::host::ContextHost>::ToolDiscoverySession;
    fn rebase_discovery(
        discovery: &<Self::CtxHost as tool_context::host::ContextHost>::ToolDiscoverySession,
        specs: Vec<tool_types::ToolSpec>,
    ) -> <Self::CtxHost as tool_context::host::ContextHost>::ToolDiscoverySession;
    fn exposed_specs(
        discovery: &<Self::CtxHost as tool_context::host::ContextHost>::ToolDiscoverySession,
    ) -> Vec<tool_types::ToolSpec>;
    fn system_prompt(model: Option<&str>, root: Option<&str>) -> Self::Prompt;
    fn runtime_prompt(
        prompt: Self::Prompt,
        model: Option<&str>,
        root: Option<&str>,
        ids: &[String],
        options: &Value,
    ) -> Self::Prompt;
    fn deliver_model_events(
        context: &ToolUseContext<Self::CtxHost>,
        messages: &mut Vec<Value>,
    ) -> anyhow::Result<bool>;
    fn team_instructions(session: &str, enabled: bool) -> String;

    fn stop_hook(
        context: Arc<ToolUseContext<Self::CtxHost>>,
        interrupt: bool,
        active: bool,
        message: Option<&str>,
    ) -> anyhow::Result<plugin_hooks::hook_stop::Outcome>;
}
