use super::core::Agent;
use crate::memory_loader::{DefaultMemoryLoader, MemoryLoader};
use crate::prompt::SystemPromptBuilder;
use agent_approval::ApprovalManager;
use agent_memory::Memory;
use agent_observability::Observer;
use model_types::Provider;
use agent_security::SecurityPolicy;
use tool_types::Tool;
use anyhow::Result;
use runtime_time::zones::NamedTimeZone as Tz;
use std::sync::Arc;

pub struct AgentBuilder<H: super::AgentHost> {
    host: std::marker::PhantomData<H>,
    provider: Option<Box<dyn Provider>>,
    tools: Option<Vec<Box<dyn Tool>>>,
    memory: Option<Arc<dyn Memory>>,
    observer: Option<Arc<dyn Observer>>,
    security: Option<Arc<SecurityPolicy>>,
    prompt_builder: Option<SystemPromptBuilder>,
    approval: Option<Arc<ApprovalManager>>,
    memory_loader: Option<Box<dyn MemoryLoader>>,
    config: Option<config_agent::AgentDefinitionConfig>,
    model_name: Option<String>,
    temperature: Option<f64>,
    workspace_dir: Option<std::path::PathBuf>,
    skills: Option<Vec<agent_skills::types::Skill>>,
    skills_prompt_mode: Option<agent_config::schema::SkillsPromptInjectionMode>,
    auto_save: Option<bool>,
    multimodal_config: Option<config_tools::MultimodalConfig>,
    timezone: Option<Tz>,
}

impl<H: super::AgentHost> Default for AgentBuilder<H> {
    fn default() -> Self {
        Self::new()
    }
}

impl<H: super::AgentHost> AgentBuilder<H> {
    pub fn new() -> Self {
        Self {
            host: std::marker::PhantomData,
            provider: None,
            tools: None,
            memory: None,
            observer: None,
            security: None,
            prompt_builder: None,
            approval: None,
            memory_loader: None,
            config: None,
            model_name: None,
            temperature: None,
            workspace_dir: None,
            skills: None,
            skills_prompt_mode: None,
            auto_save: None,
            multimodal_config: None,
            timezone: None,
        }
    }

    pub fn provider(mut self, provider: Box<dyn Provider>) -> Self {
        self.provider = Some(provider);
        self
    }

    pub fn tools(mut self, tools: Vec<Box<dyn Tool>>) -> Self {
        self.tools = Some(tools);
        self
    }

    pub fn memory(mut self, memory: Arc<dyn Memory>) -> Self {
        self.memory = Some(memory);
        self
    }

    pub fn observer(mut self, observer: Arc<dyn Observer>) -> Self {
        self.observer = Some(observer);
        self
    }

    pub fn security(mut self, security: Arc<SecurityPolicy>) -> Self {
        self.security = Some(security);
        self
    }

    pub fn prompt_builder(mut self, prompt_builder: SystemPromptBuilder) -> Self {
        self.prompt_builder = Some(prompt_builder);
        self
    }

    pub fn approval(mut self, approval: ApprovalManager) -> Self {
        self.approval = Some(Arc::new(approval));
        self
    }

    pub fn memory_loader(mut self, memory_loader: Box<dyn MemoryLoader>) -> Self {
        self.memory_loader = Some(memory_loader);
        self
    }

    pub fn config(mut self, config: config_agent::AgentDefinitionConfig) -> Self {
        self.config = Some(config);
        self
    }

    pub fn model_name(mut self, model_name: String) -> Self {
        self.model_name = Some(model_name);
        self
    }

    pub fn temperature(mut self, temperature: f64) -> Self {
        self.temperature = Some(temperature);
        self
    }

    pub fn workspace_dir(mut self, workspace_dir: std::path::PathBuf) -> Self {
        self.workspace_dir = Some(workspace_dir);
        self
    }

    pub fn skills(mut self, skills: Vec<agent_skills::types::Skill>) -> Self {
        self.skills = Some(skills);
        self
    }

    pub fn skills_prompt_mode(
        mut self,
        skills_prompt_mode: agent_config::schema::SkillsPromptInjectionMode,
    ) -> Self {
        self.skills_prompt_mode = Some(skills_prompt_mode);
        self
    }

    pub fn auto_save(mut self, auto_save: bool) -> Self {
        self.auto_save = Some(auto_save);
        self
    }

    pub fn multimodal_config(
        mut self,
        multimodal_config: config_tools::MultimodalConfig,
    ) -> Self {
        self.multimodal_config = Some(multimodal_config);
        self
    }

    pub fn timezone(mut self, timezone: Tz) -> Self {
        self.timezone = Some(timezone);
        self
    }

    pub fn build(self) -> Result<Agent<H>> {
        let tools = self.tools.ok_or_else(|| anyhow::anyhow!("tools are required"))?;
        let tool_specs = tools.iter().map(|tool| tool.spec()).collect();

        let workspace_dir = self.workspace_dir.unwrap_or_else(|| std::path::PathBuf::from("."));
        let skills = self.skills.unwrap_or_default();
        let config = self.config.unwrap_or_default();
        let skills_prompt_mode = config
            .skill_prompt_injection_mode
            .or(self.skills_prompt_mode)
            .unwrap_or_default();
        let skill_session = crate::core::skills::CoreSkillSession::<H>::new(
            workspace_dir.clone(),
            skills.clone(),
            config.clone(),
        );

        Ok(Agent {
            provider: self.provider.ok_or_else(|| anyhow::anyhow!("provider is required"))?,
            tools,
            _tool_specs: tool_specs,
            memory: self.memory.ok_or_else(|| anyhow::anyhow!("memory is required"))?,
            observer: self.observer.ok_or_else(|| anyhow::anyhow!("observer is required"))?,
            security: self.security,
            prompt_builder: self.prompt_builder.unwrap_or_else(SystemPromptBuilder::with_defaults),
            approval: self.approval,
            memory_loader: self
                .memory_loader
                .unwrap_or_else(|| Box::new(DefaultMemoryLoader::default())),
            config,
            model_name: self.model_name.unwrap_or_default(),
            temperature: self.temperature.unwrap_or(0.7),
            workspace_dir,
            skills,
            skills_prompt_mode,
            auto_save: self.auto_save.unwrap_or(false),
            history: Vec::new(),
            multimodal_config: self.multimodal_config.unwrap_or_default(),
            timezone: self.timezone.unwrap_or(runtime_time::zones::SHANGHAI),
            skill_session,
        })
    }
}
