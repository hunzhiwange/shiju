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

pub async fn run_collaboration(message: &str, keys: &[String], jsonl: bool) -> Result<()> {
    use super::collaboration::{execute, failure, finish};
    use cli_gateway_transport::collaboration::CollaborationExit;

    let request = uuid::Uuid::new_v4().to_string();
    let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
    let runtime = if message.trim().is_empty() {
        Err((CollaborationExit::Rejected, "--collaborate requires a non-empty message"))
    } else {
        super::setup::collaboration_gateway().await.map_err(|_| {
            (CollaborationExit::Unavailable, "gateway configuration or project unavailable")
        })
    };
    match runtime {
        Ok(rt) => execute(&rt, &request, message, keys, jsonl, &mut out, &mut err).await,
        Err((exit, reason)) => finish(failure(&request, exit, reason), jsonl, &mut out, &mut err),
    }
}
