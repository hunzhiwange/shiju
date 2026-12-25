pub use session_engine::compaction::{
    CompactionOutcome, CompactionStats, CreateInput, PRUNE_MINIMUM, PRUNE_PROTECT, ProcessInput,
    create, event, is_overflow, prune, restore_invoked_skills_after_compaction,
};
type Host = crate::tools::context::AgentContextHost;
impl session_engine::compaction::CompactionHost for Host {
    fn snapshot(session: &str) -> anyhow::Result<Option<super::ui_types::ChatSession>> {
        #[cfg(target_arch = "wasm32")]
        let _ = session;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(project) = crate::project::instance::project() {
            return super::ui_store::load_session_scoped_for_tenant_fallible(
                &super::ui_store::current_tenant_scope(),
                session,
                Some(&project.id),
            );
        }
        Ok(None)
    }
    fn project_message(message: &super::ui_types::ChatMessage) -> Vec<serde_json::Value> {
        let role = match message.role {
            super::ui_types::ChatRole::User => super::session::Role::User,
            super::ui_types::ChatRole::Assistant => super::session::Role::Assistant,
            super::ui_types::ChatRole::Tool => super::session::Role::Tool,
            super::ui_types::ChatRole::System => super::session::Role::System,
            super::ui_types::ChatRole::Developer => super::session::Role::Developer,
        };
        super::processor::llm_messages::session_message_to_llm_messages(&super::session::Message {
            role,
            content: message.content.clone(),
        })
    }
    async fn get_model(
        provider: &str,
        model: &str,
    ) -> Result<crate::provider::provider::Model, String> {
        crate::provider::provider::get_model(provider, model).await.map_err(|e| e.to_string())
    }
    async fn summarize_async(
        session: String,
        history: Vec<serde_json::Value>,
        model: String,
        limit: crate::provider::provider::ModelLimit,
    ) -> Result<String, String> {
        super::compaction_summary::summarize_async(session, history, model, limit).await
    }
}
pub async fn process(
    input: ProcessInput,
    model: &crate::provider::provider::Model,
) -> Result<CompactionOutcome, super::session::Error> {
    session_engine::compaction::process::<Host>(input, model).await
}
pub async fn process_session(
    session: &str,
    parent: &str,
    auto: bool,
) -> Result<CompactionOutcome, super::session::Error> {
    session_engine::compaction::process_session::<Host>(session, parent, auto).await
}
#[cfg(test)]
#[path = "compaction_tests.rs"]
pub(crate) mod compaction_tests;
