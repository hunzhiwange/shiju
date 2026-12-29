//! Project-local policy shared by catalog reads and controlled dispatch.
use std::collections::BTreeMap;

use config_agent::AgentDefinitionConfig;
use config_agent_profile::{AgentDefault, AgentRuntime};
use config_aggregate::Config;
use vw_api_session::{
    CollaborationAgent, CollaborationError as Error, CollaborationModelSource as Source,
};

use crate::{stream::resolve_delegate_policy, stream_host::StreamHost};

pub fn candidates(config: &Config) -> BTreeMap<String, AgentDefinitionConfig> {
    tool_assembly::agents::enabled_delegate_agents(&config.agents)
        .into_iter()
        .filter(|(key, a)| !key.is_empty() && key.trim() == key && !a.hidden && a.max_depth > 0)
        .collect()
}

pub fn parent_allowed(key: &str, agent: &AgentDefinitionConfig) -> Result<(), Error> {
    if !agent.enabled || !config_agent::can_delegate_from_agent(key) {
        return Err(Error::Denied);
    }
    if !matches!(agent.runtime, AgentRuntime::Native) {
        return Err(Error::InsufficientCapability);
    }
    Ok(())
}

fn check_model(agent: &AgentDefinitionConfig, requested: Option<&str>) -> Result<(), Error> {
    if agent.force_model_selection {
        if !agent.has_complete_model_binding() {
            return Err(Error::MissingModel);
        }
        if requested.is_some_and(|m| m != format!("{}/{}", agent.provider, agent.model)) {
            return Err(Error::ModelConflict);
        }
    }
    Ok(())
}

pub async fn parent_policy<H: StreamHost>(
    config: &Config,
    key: &str,
    agent: AgentDefinitionConfig,
    model: Option<String>,
    tools: Option<Vec<String>>,
) -> Result<crate::stream::DelegateRequestOverrides, Error> {
    parent_allowed(key, &agent)?;
    check_model(&agent, model.as_deref())?;
    crate::stream::resolve_delegate_overrides_from_config::<H>(
        key.to_owned(),
        agent,
        config,
        tools,
        model,
    )
    .await
    .map_err(|_| Error::Denied)
}

/// AgentTool sends a complete forced binding or the inherited parent model.
/// A fixed default only takes effect when the child request omits the model.
pub fn describe(
    key: String,
    agent: &AgentDefinitionConfig,
    parent: Option<&str>,
    requested: Option<&str>,
) -> Result<CollaborationAgent, Error> {
    let (runtime, reason) = match &agent.runtime {
        AgentRuntime::Native => ("native", None),
        AgentRuntime::Acp { backend } => (
            if backend == "employee-acp" { "employee" } else { "acp" },
            crate::acp_options::controlled_backend(
                backend,
                vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel,
            )
            .err(),
        ),
    };
    let source = if agent.force_model_selection {
        Source::Forced
    } else if parent.is_none() && matches!(agent.defaults.model, AgentDefault::Fixed(_)) {
        Source::Default
    } else {
        Source::Inherited
    };
    let mut row = CollaborationAgent {
        display_name: agent
            .label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&key)
            .to_owned(),
        key,
        runtime: runtime.into(),
        effective_model: None,
        model_source: source,
        unavailable_reason: reason,
    };
    if reason.is_some() {
        return Ok(row);
    }
    if let Err(error) = check_model(agent, requested) {
        if error == Error::ModelConflict {
            return Err(error);
        }
        row.unavailable_reason = Some(error);
        return Ok(row);
    }
    let inherited = parent.filter(|_| !agent.force_model_selection).map(str::to_owned);
    row.effective_model =
        resolve_delegate_policy(row.key.clone(), agent.clone(), None, None, inherited)
            .map_err(|_| Error::ModelConflict)?
            .model;
    if row.effective_model.is_none()
        || (runtime == "acp"
            && !row
                .effective_model
                .as_deref()
                .and_then(|m| m.split_once('/'))
                .is_some_and(|(p, m)| !p.trim().is_empty() && p != "acp" && !m.trim().is_empty()))
    {
        row.unavailable_reason = Some(Error::MissingModel)
    } else if requested.is_some() && row.effective_model.as_deref() != requested {
        return Err(Error::ModelConflict);
    }
    Ok(row)
}

pub async fn available_model(model: &str) -> bool {
    let Some((provider, id)) = model.split_once('/') else { return false };
    agent_provider::provider::get_model(provider, id).await.is_ok_and(|m| {
        m.provider_id != "acp"
            && !matches!(
                m.api.adapter.trim(),
                "acp" | "agent-client-protocol" | "agent_client_protocol"
            )
            && m.capabilities.input.text
            && m.capabilities.output.text
    })
}
