use vw_agent::config::Config;
use anyhow::Result;

#[cfg(test)]
use self::tests::run_tui;
use super::setup::CliSetup;
#[cfg(not(test))]
fn run_tui(config: &Config, setup: &CliSetup) -> Result<()> {
    let runtime = super::setup::setup_gateway_runtime(config)
        .map_err(|error| anyhow::anyhow!(error))?;
    cli_interaction::run_tui(runtime, &setup.model_name)
}

pub(crate) async fn run_interactive(
    config: &Config,
    setup: &CliSetup,
    _final_output: &mut String,
) -> Result<()> {
    run_tui(config, setup)
}

#[cfg(test)]
mod tests;
