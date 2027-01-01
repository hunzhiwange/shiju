use config_agent::{DEFAULT_MAX_PARALLEL_SUBAGENTS, DelegateAgentConfig, MAX_PARALLEL_SUBAGENTS};
use std::collections::HashMap;

pub fn agent_tool_parallel_limit(
    agents: &HashMap<String, DelegateAgentConfig>,
    agent_name: &str,
) -> usize {
    agents
        .get(agent_name)
        .map(|config| config.max_parallel_subagents)
        .unwrap_or(DEFAULT_MAX_PARALLEL_SUBAGENTS)
        .clamp(1, MAX_PARALLEL_SUBAGENTS)
}

pub fn enabled_delegate_agents(
    agents: &HashMap<String, DelegateAgentConfig>,
) -> HashMap<String, DelegateAgentConfig> {
    agent_config::catalog::merged_agent_catalog(agents)
        .into_iter()
        .filter(|(_, config)| config.enabled && config.allow_as_subagent)
        .collect()
}

pub fn extend_project_skills(
    enabled: &mut HashMap<String, DelegateAgentConfig>,
    project_skill_names: &[String],
) {
    for config in enabled.values_mut() {
            if matches!(config.defaults.skills, config_agent_profile::AgentDefault::Fixed(_))
        {
            continue;
        }
        config.allowed_skills.extend(project_skill_names.iter().cloned());
        config.allowed_skills.sort();
        config.allowed_skills.dedup();
    }

}
