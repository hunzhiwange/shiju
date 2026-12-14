use std::io::Write;

use anyhow::Result;
use clap::Subcommand;

use cli_api_core::context::ApiContext;
use cli_api_core::output;

#[derive(Subcommand, Debug)]
pub enum SystemCommands {
    Health,
    Metrics,
    Status,
    Tools,
    McpInspect,
    ApiHealth,
    GlobalHealth,
    Models,
    Path,
    Vcs,
    Commands,
    Agents,
    Skills,
    CliTools,
}

pub async fn run(
    command: SystemCommands,
    context: &ApiContext,
    writer: &mut impl Write,
) -> Result<()> {
    let client = gateway_system::GatewaySystemClient::new(context.client().transport().clone());
    let response = match command {
        SystemCommands::Health => client.system_health().await,
        SystemCommands::Metrics => {
            let metrics = client.system_metrics().await.map_err(anyhow::Error::msg)?;
            return output::write_text(writer, &metrics);
        }
        SystemCommands::Status => client.system_status().await,
        SystemCommands::Tools => client.system_tools().await,
        SystemCommands::McpInspect => client.system_mcp_inspect().await,
        SystemCommands::ApiHealth => client.system_api_health().await,
        SystemCommands::GlobalHealth => client.system_global_health().await,
        SystemCommands::Models => client.system_models().await,
        SystemCommands::Path => client.system_path(context.directory()).await,
        SystemCommands::Vcs => client.system_vcs(context.directory()).await,
        SystemCommands::Commands => client.system_commands(context.directory()).await,
        SystemCommands::Agents => client.system_agents(context.directory()).await,
        SystemCommands::Skills => client.system_skills(context.directory()).await,
        SystemCommands::CliTools => client.system_cli_tools().await,
    }
    .map_err(anyhow::Error::msg)?;

    output::write_json(writer, &response, context.output_format())
}
