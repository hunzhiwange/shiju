use std::io::{Read, Write};

use anyhow::Result;
use clap::Subcommand;
use serde_json::{Value, json};

use cli_api_core::context::ApiContext;
use cli_api_core::input::read_json_input;
use cli_api_core::output;

#[derive(Subcommand, Debug)]
pub enum ProviderCommands {
    List,
    ConnectionMethods,
    Connections,
    Connect {
        #[arg(value_parser = parse_required_value)]
        provider_id: String,
        #[arg(long, value_parser = parse_required_value)]
        method: String,
        #[arg(long, value_parser = parse_required_value)]
        input: Option<String>,
    },
    Select {
        #[arg(value_parser = parse_required_value)]
        connection_id: String,
    },
    Disconnect {
        #[arg(value_parser = parse_required_value)]
        connection_id: String,
    },
    ConnectionFlow {
        #[command(subcommand)]
        command: ProviderConnectionFlowCommands,
    },
}

#[derive(Subcommand, Debug)]
pub enum ProviderConnectionFlowCommands {
    Status {
        #[arg(value_parser = parse_required_value)]
        method_id: String,
        #[arg(value_parser = parse_required_value)]
        flow_id: String,
    },
    Cancel {
        #[arg(value_parser = parse_required_value)]
        method_id: String,
        #[arg(value_parser = parse_required_value)]
        flow_id: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum ControlCommands {
    Auth {
        #[command(subcommand)]
        command: AuthCommands,
    },
    Hooks {
        #[command(subcommand)]
        command: HookCommands,
    },
    Global {
        #[command(subcommand)]
        command: GlobalControlCommands,
    },
    Instance {
        #[command(subcommand)]
        command: InstanceControlCommands,
    },
}

#[derive(Subcommand, Debug)]
pub enum AuthCommands {
    Set {
        #[arg(value_parser = parse_required_value)]
        provider_id: String,
        #[arg(long, value_parser = parse_required_value)]
        input: String,
    },
    Remove {
        #[arg(value_parser = parse_required_value)]
        provider_id: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum HookCommands {
    List,
    Trust {
        #[arg(long, value_parser = parse_required_value)]
        plugin_id: String,
        #[arg(long, value_parser = parse_required_value)]
        hook_hash: String,
    },
    Revoke {
        #[arg(long, value_parser = parse_required_value)]
        plugin_id: String,
        #[arg(long, value_parser = parse_required_value)]
        hook_hash: String,
    },
    Audit,
}

#[derive(Subcommand, Debug)]
pub enum GlobalControlCommands {
    Dispose,
}

#[derive(Subcommand, Debug)]
pub enum InstanceControlCommands {
    Dispose,
}

impl ControlCommands {
    pub fn dangerous_operation(
        &self,
        directory: Option<&str>,
        platform: &str,
        company: &str,
    ) -> Option<String> {
        let tenant = format!("{platform}/{company}");
        match self {
            Self::Auth { command: AuthCommands::Remove { provider_id } } => {
                Some(format!("remove auth for provider '{provider_id}' in tenant {tenant}"))
            }
            Self::Hooks { command: HookCommands::Trust { plugin_id, hook_hash } } => Some(format!(
                "trust hook '{hook_hash}' for plugin '{plugin_id}' in tenant {tenant}"
            )),
            Self::Hooks { command: HookCommands::Revoke { plugin_id, hook_hash } } => Some(
                format!("revoke hook '{hook_hash}' for plugin '{plugin_id}' in tenant {tenant}"),
            ),
            Self::Global { command: GlobalControlCommands::Dispose } => {
                Some(format!("dispose all instances for tenant {tenant}"))
            }
            Self::Instance { command: InstanceControlCommands::Dispose } => Some(format!(
                "dispose instance for directory '{}' in tenant {tenant}",
                directory.unwrap_or("<gateway-default>")
            )),
            Self::Auth { command: AuthCommands::Set { .. } }
            | Self::Hooks { command: HookCommands::List | HookCommands::Audit } => None,
        }
    }
}

pub async fn run_provider<R: Read, W: Write>(
    command: ProviderCommands,
    context: &ApiContext,
    stdin: &mut R,
    writer: &mut W,
) -> Result<()> {
    let client = gateway_model_provider::GatewayModelProviderClient::new(
        context.client().transport().clone(),
    );
    let directory = context.directory();
    let response = match command {
        ProviderCommands::List => json!(
            client
                .provider_list(directory)
                .await
                .map_err(anyhow::Error::msg)?
        ),
        ProviderCommands::ConnectionMethods => {
            json!(
                client
                    .provider_connection_methods(directory)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        ProviderCommands::Connections => {
            json!(
                client
                    .provider_connections(directory)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        ProviderCommands::Connect {
            provider_id,
            method,
            input,
        } => {
            let input = input
                .map(|source| read_json_input(&source, stdin))
                .transpose()?
                .unwrap_or_default();
            let request = gateway_model_provider::ProviderConnectRequest {
                provider_id,
                method_id: method,
                input,
            };
            json!(
                client
                    .connect_provider(directory, &request)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        ProviderCommands::Select { connection_id } => {
            json!(
                client
                    .select_provider_connection(directory, &connection_id)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        ProviderCommands::Disconnect { connection_id } => {
            json!(
                client
                    .disconnect_provider(directory, &connection_id)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        ProviderCommands::ConnectionFlow {
            command: ProviderConnectionFlowCommands::Status { method_id, flow_id },
        } => {
            json!(
                client
                    .provider_connection_flow(directory, &method_id, &flow_id)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        ProviderCommands::ConnectionFlow {
            command: ProviderConnectionFlowCommands::Cancel { method_id, flow_id },
        } => {
            json!(
                client
                    .cancel_provider_connection_flow(directory, &method_id, &flow_id)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
    };
    output::write_json(writer, &response, context.output_format())
}

pub async fn run<R: Read, W: Write>(
    command: ControlCommands,
    context: &ApiContext,
    stdin: &mut R,
    writer: &mut W,
) -> Result<()> {
    let client = context.client();
    let response = match command {
        ControlCommands::Auth { command: AuthCommands::Set { provider_id, input } } => {
            let info = read_json_input(&input, stdin)?;
            json!(gateway_model_provider::GatewayModelProviderClient::new(client.transport().clone()).set_provider_auth(context.directory(), &provider_id, &info).await.map_err(anyhow::Error::msg)?)
        }
        ControlCommands::Auth { command: AuthCommands::Remove { provider_id } } => {
            json!(gateway_model_provider::GatewayModelProviderClient::new(client.transport().clone()).remove_provider_auth(context.directory(), &provider_id).await.map_err(anyhow::Error::msg)?)
        }
        ControlCommands::Hooks { command: HookCommands::List } => {
            json!(client.hooks_get().await.map_err(anyhow::Error::msg)?)
        }
        ControlCommands::Hooks { command: HookCommands::Trust { plugin_id, hook_hash } } => {
            json!(client.hook_trust(&plugin_id, &hook_hash).await.map_err(anyhow::Error::msg)?)
        }
        ControlCommands::Hooks { command: HookCommands::Revoke { plugin_id, hook_hash } } => {
            json!(client.hook_revoke(&plugin_id, &hook_hash).await.map_err(anyhow::Error::msg)?)
        }
        ControlCommands::Hooks { command: HookCommands::Audit } => {
            json!(client.hook_audit_get().await.map_err(anyhow::Error::msg)?)
        }
        ControlCommands::Global { command: GlobalControlCommands::Dispose } => {
            let disposed = gateway_interaction::GatewayInteractionClient::new(client.transport().clone()).global_dispose().await.map_err(anyhow::Error::msg)?;
            dispose_response(context, "global", disposed)
        }
        ControlCommands::Instance { command: InstanceControlCommands::Dispose } => {
            let disposed =
                gateway_interaction::GatewayInteractionClient::new(client.transport().clone()).instance_dispose(context.directory()).await.map_err(anyhow::Error::msg)?;
            dispose_response(context, "instance", disposed)
        }
    };

    output::write_json(writer, &response, context.output_format())
}

fn dispose_response(context: &ApiContext, scope: &str, disposed: bool) -> Value {
    let tenant = context.client().endpoint().tenant_scope();
    let directory = if scope == "instance" { context.directory() } else { None };
    json!({
        "disposed": disposed,
        "target": {
            "scope": scope,
            "platform": tenant.platform_id().as_ref(),
            "company": tenant.company_id().as_ref(),
            "directory": directory,
        }
    })
}

fn parse_required_value(value: &str) -> Result<String, String> {
    if value.trim().is_empty() {
        return Err("value must not be empty".to_string());
    }
    Ok(value.to_string())
}
