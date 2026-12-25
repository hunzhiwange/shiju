use crate::{config::Config, observability::Observer, tools::Tool};
pub use agent_loop::query_engine::{
    QueryEngineBudgetSnapshot, QueryEngineSessionState, QueryEngineSnapshot, QueryEngineUsage,
};
use anyhow::Result;
use model_types::{ChatMessage, Provider};
use std::sync::Arc;
pub type QueryEngine =
    agent_loop::query_engine::QueryEngine<super::core::skills::NativeCoreSkillHost>;
#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
impl agent_loop::query_engine::QueryEngineHost for super::core::skills::NativeCoreSkillHost {
    fn assemble_tools(config: &Config, session_id: &str) -> Result<Vec<Box<dyn Tool>>> {
        let runtime = crate::runtime::create_runtime(&config.security.sandbox);
        let security = Arc::new(crate::security::SecurityPolicy::from_configs(
            &config.autonomy,
            &config.security,
            &config.workspace_dir,
        ));
        let tools = crate::tools::all_tools_with_runtime(
            Arc::new(config.clone()),
            &security,
            runtime,
            &config.browser,
            &config.http_request,
            &config.web_fetch,
            &config.workspace_dir,
            &config.agents,
            config.api_key.as_deref(),
            config,
            Some(session_id),
        );
        Ok(tools)
    }
    async fn team_runtime_instructions(session: &str, enabled: bool) -> String {
        crate::session::system::team_runtime_instructions(session, enabled).await
    }
    async fn restore_history(
        session: &str,
        source: &[serde_json::Value],
    ) -> std::result::Result<Vec<serde_json::Value>, String> {
        crate::session::compaction_checkpoint::restore(session, source).await
    }
    async fn agent_turn(
        provider: &dyn Provider,
        history: &mut Vec<ChatMessage>,
        tools: &[Box<dyn Tool>],
        observer: &dyn Observer,
        provider_name: &str,
        model: &str,
        temperature: f64,
        silent: bool,
        multimodal: &crate::config::MultimodalConfig,
        max_iterations: usize,
        hooks: Option<Arc<crate::hooks::HookRunner>>,
        skills: Option<&mut super::core::skills::CoreSkillSession>,
    ) -> Result<String> {
        super::core::agent_turn(
            provider,
            history,
            tools,
            observer,
            provider_name,
            model,
            temperature,
            silent,
            multimodal,
            max_iterations,
            hooks,
            skills,
        )
        .await
    }
}
#[cfg(test)]
#[path = "../../../../libs/agent-loop/src/query_engine_test_binding.rs"]
mod test_binding;
