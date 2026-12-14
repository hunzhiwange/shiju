#[cfg(not(test))]
use super::interactive::run_interactive;
#[cfg(test)]
use super::run_tests::{run_interactive, run_single_message, setup_cli};
#[cfg(not(test))]
use super::setup::setup_cli;
#[cfg(not(test))]
use super::single_message::run_single_message;
use vw_agent::config::Config;
use vw_agent::observability::ObserverEvent;
use anyhow::Result;
use std::time::Instant;

pub async fn run(
    config: Config,
    message: Option<String>,
    provider_override: Option<String>,
    model_override: Option<String>,
    temperature: f64,
    _peripheral_overrides: Vec<String>,
    interactive: bool,
) -> Result<String> {
    let setup =
        setup_cli(&config, interactive, provider_override.as_deref(), model_override.as_deref())?;

    let start = Instant::now();

    let mut final_output = String::new();

    if let Some(msg) = message {
        let response = run_single_message(&config, &setup, msg, temperature).await?;
        final_output = response;
    } else {
        run_interactive(&config, &setup, &mut final_output).await?;
    }

    let duration = start.elapsed();

    setup.observer.record_event(&ObserverEvent::AgentEnd {
        provider: setup.provider_name.to_string(),
        model: setup.model_name.to_string(),
        duration,
        tokens_used: None,
        cost_usd: None,
    });

    Ok(final_output)
}
