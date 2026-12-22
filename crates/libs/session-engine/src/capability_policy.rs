pub struct NativeAgentDefaults {
    pub effective: std::sync::Arc<agent_defaults::EffectiveDefaults>,
    pub skills_fixed: bool,
    pub mcp_fixed: bool,
    pub permission_fixed: bool,
}

pub async fn native_agent_defaults<H: NativeDefaultsHost + crate::admission_host::AdmissionHost>(
    config: &agent_config::runtime::Config,
    key: &str,
    explicit_model: Option<&str>,
    workspace: &std::path::Path,
) -> anyhow::Result<Option<NativeAgentDefaults>> {
    use agent_defaults::{DefaultSelection, DefaultsContext, resolve};
    use config_agent_profile::{AgentDefault, AgentModelReference, AgentRuntime};
    let agents = config_agent::merged_agent_configs(&config.agents);
    let agent = agents.get(key).ok_or_else(|| anyhow::anyhow!("unknown agent: {key}"))?;
    if !matches!(agent.runtime, AgentRuntime::Native) {
        return Ok(None);
    }
    let skills_fixed = matches!(agent.defaults.skills, AgentDefault::Fixed(_));
    let mcp_fixed = matches!(agent.defaults.mcp, AgentDefault::Fixed(_));
    let permission_fixed = matches!(agent.defaults.permission, AgentDefault::Fixed(_));
    if !(skills_fixed
        || !agent.allowed_skills.is_empty()
        || mcp_fixed
        || permission_fixed
        || agent.force_model_selection
        || matches!(agent.defaults.model, AgentDefault::Fixed(_)))
    {
        return Ok(None);
    }
    let model = explicit_model
        .filter(|value| !value.trim().is_empty())
        .map(|value| {
            let (provider, model) =
                value.split_once('/').ok_or_else(|| anyhow::anyhow!("invalid model reference"))?;
            Ok::<_, anyhow::Error>(AgentModelReference {
                provider: provider.into(),
                model: model.into(),
            })
        })
        .transpose()?;
    let mut context = DefaultsContext {
        permission_ceiling: <H as crate::admission_host::AdmissionHost>::permission_ceiling(key).await?,
        ..Default::default()
    };
    context.skills = <H as crate::admission_host::AdmissionHost>::skills(workspace, config);
    if mcp_fixed {
        context.mcp = <H as crate::admission_host::AdmissionHost>::mcp(workspace, &AgentRuntime::Native).await?;
    }
    let inherited =
        DefaultSelection { skills: Some(agent.allowed_skills.clone()), ..Default::default() };
    let effective =
        resolve(agent, &DefaultSelection { model, ..Default::default() }, &inherited, &context)?;
    for skill in &effective.skills {
        if effective.permission_action("skill", skill) == permission_runtime::next::Action::Deny {
            anyhow::bail!("default skill is denied by permission policy");
        }
    }
    Ok(Some(NativeAgentDefaults {
        effective: std::sync::Arc::new(effective),
        skills_fixed,
        mcp_fixed,
        permission_fixed,
    }))
}

pub trait NativeDefaultsHost {
    fn skills(workspace: &std::path::Path, config: &agent_config::runtime::Config) -> std::collections::HashMap<String,bool>;
    fn mcp(workspace: &std::path::Path, runtime: &config_agent_profile::AgentRuntime) -> impl Future<Output=anyhow::Result<std::collections::HashMap<String,bool>>> + Send;
    fn permission_ceiling(key: &str) -> impl Future<Output=anyhow::Result<permission_runtime::next::Ruleset>> + Send;
}
impl<H: crate::admission_host::AdmissionHost> NativeDefaultsHost for H {
    fn skills(workspace: &std::path::Path, config: &agent_config::runtime::Config) -> std::collections::HashMap<String,bool> { <H as crate::admission_host::AdmissionHost>::skills(workspace,config) }
    async fn mcp(workspace: &std::path::Path, runtime: &config_agent_profile::AgentRuntime) -> anyhow::Result<std::collections::HashMap<String,bool>> { <H as crate::admission_host::AdmissionHost>::mcp(workspace,runtime).await }
    async fn permission_ceiling(key: &str) -> anyhow::Result<permission_runtime::next::Ruleset> { <H as crate::admission_host::AdmissionHost>::permission_ceiling(key).await }
}
