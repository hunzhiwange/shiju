use super::core::Agent;
use crate::app::agent::config::Config;
use anyhow::Result;

pub async fn run(
    config: Config,
    message: Option<String>,
    provider_override: Option<String>,
    model_override: Option<String>,
    temperature: f64,
) -> Result<String> {
    agent_loop::run::run_with_agent_factory(
        config,
        message,
        provider_override,
        model_override,
        temperature,
        Agent::from_config,
    )
    .await
}
