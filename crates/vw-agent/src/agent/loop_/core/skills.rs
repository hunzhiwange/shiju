use crate::{
    config::Config,
    skills::{InvokedSkillRecord, Skill},
    tools::ToolUseContext,
};
use agent_loop::core::skills::CoreSkillHost;
use serde_json::Value;
use std::{collections::BTreeSet, path::Path};
#[derive(Clone)]
pub struct NativeCoreSkillHost;
pub type CoreSkillSession = agent_loop::core::skills::CoreSkillSession<NativeCoreSkillHost>;
#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
impl CoreSkillHost for NativeCoreSkillHost {
    type Context = crate::tools::context::AgentContextHost;
    fn current_tenant_scope() -> vw_api_transport::id::TenantScope {
        crate::session::ui_store::current_tenant_scope()
    }
    fn load_skills_with_config(directory: &Path, config: &Config) -> Vec<Skill> {
        crate::skills::load_skills_with_config(directory, config)
    }
    async fn get_model(
        provider: &str,
        model: &str,
    ) -> Result<model_types::Model, agent_provider::provider::CatalogError> {
        crate::provider::provider::get_model(provider, model).await
    }
    fn explicitly_referenced_skill_names(skills: &[Skill], text: &str) -> BTreeSet<String> {
        crate::tools::skill::explicitly_referenced_skill_names(skills, [text])
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn accessible_skills(skills: Vec<Skill>, context: Option<&ToolUseContext>) -> Vec<Skill> {
        crate::tools::skill::accessible_skills(skills, context)
    }
    async fn restore(
        session: &str,
        agent: &str,
        history: &[Value],
    ) -> Result<Vec<InvokedSkillRecord>, String> {
        crate::session::skill_checkpoint::restore(session, agent, history).await
    }
    async fn save(
        session: &str,
        agent: &str,
        history: &[Value],
        records: &[InvokedSkillRecord],
    ) -> Result<(), String> {
        crate::session::skill_checkpoint::save(session, agent, history, records).await
    }
}
