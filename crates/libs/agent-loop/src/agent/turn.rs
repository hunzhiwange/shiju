use super::core::Agent;
use agent_memory::MemoryCategory;
use model_types::ChatMessage;
use anyhow::Result;

impl<H: super::AgentHost> Agent<H> {
    pub async fn turn(&mut self, user_message: &str) -> Result<String> {
        let context = Box::pin(self.skill_session.project_context()).await?;
        let execution = Box::pin(self.turn_in_project(user_message));
        match context {
            Some(context) => agent_project::instance::provide_context(context, execution).await,
            None => execution.await,
        }
    }

    async fn turn_in_project(&mut self, user_message: &str) -> Result<String> {
        crate::turn::turn(self, user_message, None).await
    }

    pub async fn turn_with_stream(
        &mut self,
        user_message: &str,
        on_delta: tokio::sync::mpsc::Sender<String>,
    ) -> Result<String> {
        let context = Box::pin(self.skill_session.project_context()).await?;
        let execution = Box::pin(self.turn_with_stream_in_project(user_message, on_delta));
        match context {
            Some(context) => agent_project::instance::provide_context(context, execution).await,
            None => execution.await,
        }
    }

    async fn turn_with_stream_in_project(
        &mut self,
        user_message: &str,
        on_delta: tokio::sync::mpsc::Sender<String>,
    ) -> Result<String> {
        crate::turn::turn(self, user_message, Some(on_delta)).await
    }


}

#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
impl<H: super::AgentHost> crate::turn::TurnAgent for Agent<H> {
    fn auto_save(&self) -> bool { self.auto_save }
    async fn store_user_message(&self, message: &str) -> Result<()> {
        self.memory.store("user_msg", message, MemoryCategory::Conversation, None).await
    }
    async fn load_memory_context(&self, message: &str) -> Result<String> {
        self.memory_loader.load_context(self.memory.as_ref(), message).await
    }
    fn configured_datetime(&self) -> String {
        agent_util::locale::configured_datetime(self.timezone)
    }
    fn turn_history(&mut self) -> &mut Vec<ChatMessage> { &mut self.history }
    async fn select_model(&self, _message: &str) -> Result<String> {
        self.selected_model().await
    }
    fn system_prompt(&self) -> Result<String> { self.build_system_prompt() }
    fn begin_skill_turn(&mut self, message: &str) {
        self.skill_session.begin_turn(message, &self.history);
    }
    async fn set_skill_model(&mut self, model: &str) -> Result<()> {
        Box::pin(self.skill_session.set_model_context(model)).await
    }
    async fn execute_loop(
        &mut self,
        history: &mut Vec<ChatMessage>,
        model: &str,
        on_delta: Option<tokio::sync::mpsc::Sender<String>>,
    ) -> Result<String> {
        H::run_tool_call_loop_with_skills(
            self.provider.as_ref(), history, &self.tools, self.observer.as_ref(),
            "agent", model, self.temperature, false, self.approval.clone(), "cli",
            &self.multimodal_config, self.config.max_iterations, None, on_delta,
            None, self.security.clone(), &[], Some(&mut self.skill_session),
        ).await
    }
    fn trim_turn_history(&mut self) { self.trim_history(); }
}
