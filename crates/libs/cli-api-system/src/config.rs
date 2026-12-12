use std::io::{Read, Write};

use anyhow::Result;
use clap::Subcommand;
use serde_json::Value;

use cli_api_core::context::ApiContext;
use cli_api_core::input::read_json_input;
use cli_api_core::output;

#[derive(Subcommand, Debug)]
pub enum ConfigCommands {
    Get,
    Patch {
        #[arg(long)]
        input: String,
    },
    Global {
        #[command(subcommand)]
        command: GlobalConfigCommands,
    },
    Acp,
    Dashboard {
        #[command(subcommand)]
        command: DashboardConfigCommands,
    },
    Providers,
}

#[derive(Subcommand, Debug)]
pub enum GlobalConfigCommands {
    Get,
    Patch {
        #[arg(long)]
        input: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum DashboardConfigCommands {
    Get,
    Put {
        #[arg(long)]
        input: String,
    },
}

impl ConfigCommands {
    pub fn dangerous_operation(
        &self,
        directory: Option<&str>,
        platform: &str,
        company: &str,
    ) -> Option<String> {
        let tenant = format!("{platform}/{company}");
        match self {
            Self::Patch { .. } => Some(format!(
                "patch config for directory '{}' in tenant {tenant}",
                directory.unwrap_or("<gateway-default>")
            )),
            Self::Global { command: GlobalConfigCommands::Patch { .. } } => {
                Some(format!("patch global config for tenant {tenant}"))
            }
            Self::Dashboard { command: DashboardConfigCommands::Put { .. } } => {
                Some(format!("replace dashboard config for tenant {tenant}"))
            }
            Self::Get
            | Self::Global { command: GlobalConfigCommands::Get }
            | Self::Acp
            | Self::Dashboard { command: DashboardConfigCommands::Get }
            | Self::Providers => None,
        }
    }
}

pub async fn run<R: Read, W: Write>(
    command: ConfigCommands,
    context: &ApiContext,
    stdin: &mut R,
    writer: &mut W,
) -> Result<()> {
    let client = context.client();
    let response = match command {
        ConfigCommands::Get => gateway_config::GatewayConfigClient::new(client.transport().clone()).config_get(context.directory()).await,
        ConfigCommands::Patch { input } => {
            let patch = read_json_input(&input, stdin)?;
            gateway_config::GatewayConfigClient::new(client.transport().clone()).config_patch(context.directory(), &patch).await
        }
        ConfigCommands::Global { command: GlobalConfigCommands::Get } => {
            gateway_config::GatewayConfigClient::new(client.transport().clone()).global_config_get().await
        }
        ConfigCommands::Global { command: GlobalConfigCommands::Patch { input } } => {
            let patch = read_json_input(&input, stdin)?;
            gateway_config::GatewayConfigClient::new(client.transport().clone()).global_config_patch(&patch).await.map(|()| Value::Null)
        }
        ConfigCommands::Acp => gateway_config::GatewayConfigClient::new(client.transport().clone()).global_acp_config_get::<Value>().await,
        ConfigCommands::Dashboard { command: DashboardConfigCommands::Get } => {
            gateway_config::GatewayConfigClient::new(client.transport().clone()).dashboard_config_get().await
        }
        ConfigCommands::Dashboard { command: DashboardConfigCommands::Put { input } } => {
            let config = read_json_input(&input, stdin)?;
            gateway_config::GatewayConfigClient::new(client.transport().clone()).dashboard_config_put(&config).await
        }
        ConfigCommands::Providers => gateway_config::GatewayConfigClient::new(client.transport().clone()).config_providers(context.directory()).await,
    }
    .map_err(anyhow::Error::msg)?;

    output::write_json(writer, &response, context.output_format())
}
