use super::builder::AgentBuilder;
use crate::memory_loader::MemoryLoader;
use crate::prompt::{PromptContext, SystemPromptBuilder};
use agent_approval::ApprovalManager;
use agent_config::schema::Config;
use agent_memory::Memory;
use agent_observability::Observer;
use model_types::{ChatMessage, Provider};
use agent_security::SecurityPolicy;
use tool_types::{Tool, ToolSpec};
use anyhow::Result;
use runtime_time::zones::NamedTimeZone as Tz;
use std::sync::Arc;

pub struct Agent<H: super::AgentHost> {
    pub(crate) provider: Box<dyn Provider>,
    pub(crate) tools: Vec<Box<dyn Tool>>,
    pub(crate) _tool_specs: Vec<ToolSpec>,
    pub(crate) memory: Arc<dyn Memory>,
    pub(crate) observer: Arc<dyn Observer>,
    pub(crate) security: Option<Arc<SecurityPolicy>>,
    pub(crate) prompt_builder: SystemPromptBuilder,
    pub(crate) approval: Option<Arc<ApprovalManager>>,
    pub(crate) memory_loader: Box<dyn MemoryLoader>,
    pub(crate) config: config_agent::AgentDefinitionConfig,
    pub(crate) model_name: String,
    pub(crate) temperature: f64,
    pub(crate) workspace_dir: std::path::PathBuf,
    pub(crate) skills: Vec<agent_skills::types::Skill>,
    pub(crate) skills_prompt_mode: agent_config::schema::SkillsPromptInjectionMode,
    pub(crate) auto_save: bool,
    pub(crate) history: Vec<ChatMessage>,
    pub(crate) multimodal_config: config_tools::MultimodalConfig,
    pub(crate) timezone: Tz,
    pub(crate) skill_session: crate::core::skills::CoreSkillSession<H>,
}

impl<H: super::AgentHost> Agent<H> {
    pub fn builder() -> AgentBuilder<H> {
        AgentBuilder::new()
    }

    pub fn history(&self) -> &[ChatMessage] {
        &self.history
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.skill_session.clear();
    }

    pub fn from_config(config: &Config) -> Result<Self> {
        H::from_config(config)
    }

    pub(crate) fn trim_history(&mut self) {
        let max = self.config.max_history_messages;
        if self.history.len() <= max {
            return;
        }

        let mut system_messages = Vec::new();
        let mut other_messages = Vec::new();

        for msg in self.history.drain(..) {
            if msg.role == "system" {
                system_messages.push(msg);
            } else {
                other_messages.push(msg);
            }
        }

        if other_messages.len() > max {
            let drop_count = other_messages.len() - max;
            other_messages.drain(0..drop_count);
        }

        self.history = system_messages;
        self.history.extend(other_messages);
    }

    pub(crate) fn build_system_prompt(&self) -> Result<String> {
        let instructions = if self.provider.supports_native_tools() {
            String::new()
        } else {
            let mut s = String::new();
            s.push_str("## Tool Use Protocol\n\n");
            s.push_str("To use a tool, wrap a JSON object in <tool> tags:\n\n");
            s.push_str("```\n<tool>\n{\"name\": \"tool_name\", \"arguments\": {\"param\": \"value\"}}\n</tool>\n```\n\n");
            s
        };

        let ctx = PromptContext {
            workspace_dir: &self.workspace_dir,
            model_name: &self.model_name,
            tools: &self.tools,
            skills: &self.skills,
            skills_prompt_mode: self.skills_prompt_mode,
            dispatcher_instructions: &instructions,
            timezone: self.timezone,
        };

        self.prompt_builder.build(&ctx)
    }

    pub(crate) async fn selected_model(&self) -> Result<String> {
        if model_types::uses_default_model(Some(&self.model_name)) {
            return H::default_model().await;
        }
        Ok(self.model_name.clone())
    }

    pub async fn run_single(&mut self, message: &str) -> Result<String> {
        self.turn(message).await
    }
}

impl<H: super::AgentHost> Agent<H> {
    pub fn bind_skill_runtime_config(&mut self, config: std::sync::Arc<agent_config::runtime::Config>) {
        self.skill_session.config = Some(config);
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn skill_context_window_tokens(&self) -> usize { self.skill_session.context_window_tokens }
    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture_auto_save(&mut self, enabled: bool) { self.auto_save = enabled; }
    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture_timezone(&mut self, timezone: runtime_time::zones::NamedTimeZone) { self.timezone = timezone; }
}
