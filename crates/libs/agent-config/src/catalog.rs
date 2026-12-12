//! Official presets are derived from the ACP registry, independently of CLI availability.
use std::collections::HashMap;
use config_agent_profile::{AgentDefaults, AgentRuntime};
use config_agent::{AgentDefinitionConfig, merged_agent_configs};
pub use acp_agent_registry::agent_registry::agent_profile_sort_key;

/// Combine native role limits with editable official ACP presets and custom agents.
/// Missing official keys are regenerated; overrides cannot change their source or backend.
pub fn merged_agent_catalog(
    configured: &HashMap<String, AgentDefinitionConfig>,
) -> HashMap<String, AgentDefinitionConfig> {
    let mut catalog = merged_agent_configs(configured);
    for (backend, display_name) in acp_agent_registry::agent_registry::built_in_agent_labels() {
        let key = format!("acp-{backend}");
        let mut entry = configured.get(&key).cloned().unwrap_or_else(|| AgentDefinitionConfig {
            defaults: AgentDefaults {
                full_access: true,
                ..AgentDefaults::default()
            },
            enabled: matches!(
                backend,
                acp_agent_registry::EMPLOYEE_ACP_BACKEND
                    | "claude" | "gemini" | "opencode" | "codex" | "antigravity" | "openclaw" | "copilot"
            ),
            recommended_prompts: vec![format!(
                "请使用 {display_name} 帮我分析当前项目并完成任务。"
            )],
            ..AgentDefinitionConfig::default()
        });
        if backend == acp_agent_registry::EMPLOYEE_ACP_BACKEND {
            entry.provider.clear();
            entry.model.clear();
            entry.force_model_selection = false;
            entry.defaults = Default::default();
            entry.defaults.restrict_for_employee();
            entry.allowed_tools.clear();
            entry.allowed_skills.clear();
            if entry.label.as_deref() == Some("数字员工") {
                entry.label = None;
            }
            if entry.description.as_deref() == Some("通过 ACP 运行 数字员工。") {
                entry.description = None;
            }
        }
        if entry.label.is_none() {
            entry.label = Some(display_name.into());
        }
        if entry.description.is_none() {
            entry.description = Some(format!("通过 ACP 运行 {display_name}。"));
        }
        entry.builtin = true;
        entry.runtime = AgentRuntime::Acp { backend: backend.into() };
        entry.mode = "primary".into();
        entry.allow_as_subagent = false;
        catalog.insert(key, entry);
    }
    catalog
}

/// Load configured agents and restore the official catalog, discarding malformed maps.
pub fn load_agent_configs(cfg: &serde_json::Value) -> HashMap<String, config_agent::DelegateAgentConfig> {
    let configured = cfg
        .get("agents")
        .cloned()
        .and_then(|value| {
            serde_json::from_value::<HashMap<String, config_agent::DelegateAgentConfig>>(value).ok()
        })
        .unwrap_or_default();
    merged_agent_catalog(&configured)
}
