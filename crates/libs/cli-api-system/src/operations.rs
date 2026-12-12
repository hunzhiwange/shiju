use std::io::{Read, Write};

use anyhow::{Context, Result};
use clap::Subcommand;
use serde_json::json;
use gateway_cron::{CronAddRequest, CronUpdateRequest};

use cli_api_core::context::ApiContext;
use cli_api_core::input::read_json_input;
use cli_api_core::output;

#[derive(Subcommand, Debug)]
pub enum OperationsCommands {
    Cron {
        #[command(subcommand)]
        command: CronOperationsCommands,
    },
    Integrations {
        #[command(subcommand)]
        command: IntegrationOperationsCommands,
    },
    Memory {
        #[command(subcommand)]
        command: MemoryOperationsCommands,
    },
    Doctor {
        #[command(subcommand)]
        command: DoctorOperationsCommands,
    },
}

#[derive(Subcommand, Debug)]
pub enum CronOperationsCommands {
    List,
    Runs {
        #[arg(value_parser = parse_required_value)]
        job_id: String,
    },
    Add {
        #[arg(long, value_parser = parse_required_value)]
        input: String,
    },
    Update {
        #[arg(value_parser = parse_required_value)]
        job_id: String,
        #[arg(long, value_parser = parse_required_value)]
        input: String,
    },
    Delete {
        #[arg(value_parser = parse_required_value)]
        job_id: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum IntegrationOperationsCommands {
    List,
    Settings,
    Credentials {
        #[arg(value_parser = parse_required_value)]
        integration_id: String,
        #[arg(long, value_parser = parse_required_value)]
        input: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum MemoryOperationsCommands {
    Query {
        #[arg(long, value_parser = parse_optional_non_empty)]
        query: Option<String>,
        #[arg(long, value_parser = parse_optional_non_empty)]
        category: Option<String>,
    },
    Store {
        #[arg(long, value_parser = parse_required_value)]
        input: String,
    },
    Delete {
        #[arg(value_parser = parse_required_value)]
        key: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum DoctorOperationsCommands {
    Get,
    Post,
}

impl OperationsCommands {
    pub fn dangerous_operation(
        &self,
        _directory: Option<&str>,
        platform: &str,
        company: &str,
    ) -> Option<String> {
        let tenant = format!("{platform}/{company}");
        match self {
            Self::Cron { command: CronOperationsCommands::Delete { job_id } } => {
                Some(format!("delete cron job '{job_id}' in tenant {tenant}"))
            }
            Self::Integrations {
                command: IntegrationOperationsCommands::Credentials { integration_id, .. },
            } => Some(format!(
                "update credentials for integration '{integration_id}' in tenant {tenant}"
            )),
            Self::Memory { command: MemoryOperationsCommands::Delete { key } } => {
                Some(format!("delete memory '{key}' in tenant {tenant}"))
            }
            Self::Cron { .. }
            | Self::Integrations { .. }
            | Self::Memory { .. }
            | Self::Doctor { .. } => None,
        }
    }
}

pub async fn run<R: Read, W: Write>(
    command: OperationsCommands,
    context: &ApiContext,
    stdin: &mut R,
    writer: &mut W,
) -> Result<()> {
    let client = context.client();
    let response = match command {
        OperationsCommands::Cron { command } => match command {
            CronOperationsCommands::List => {
                json!(gateway_cron::GatewayCronClient::new(client.transport().clone()).cron_jobs_get().await.map_err(anyhow::Error::msg)?)
            }
            CronOperationsCommands::Runs { job_id } => {
                json!(gateway_cron::GatewayCronClient::new(client.transport().clone()).cron_job_runs_get(&job_id).await.map_err(anyhow::Error::msg)?)
            }
            CronOperationsCommands::Add { input } => {
                let request = parse_input::<CronAddRequest>(&input, stdin, "Cron add")?;
                json!(gateway_cron::GatewayCronClient::new(client.transport().clone()).cron_job_add(&request).await.map_err(anyhow::Error::msg)?)
            }
            CronOperationsCommands::Update { job_id, input } => {
                let request = parse_input::<CronUpdateRequest>(&input, stdin, "Cron update")?;
                json!(gateway_cron::GatewayCronClient::new(client.transport().clone()).cron_job_update(&job_id, &request).await.map_err(anyhow::Error::msg)?)
            }
            CronOperationsCommands::Delete { job_id } => {
                gateway_cron::GatewayCronClient::new(client.transport().clone()).cron_job_delete(&job_id).await.map_err(anyhow::Error::msg)?;
                json!({"deleted": true})
            }
        },
        OperationsCommands::Integrations { command } => match command {
            IntegrationOperationsCommands::List => {
                gateway_interaction::GatewayInteractionClient::new(client.transport().clone()).integrations_get().await.map_err(anyhow::Error::msg)?
            }
            IntegrationOperationsCommands::Settings => {
                gateway_interaction::GatewayInteractionClient::new(client.transport().clone()).integration_settings_get().await.map_err(anyhow::Error::msg)?
            }
            IntegrationOperationsCommands::Credentials { integration_id, input } => {
                let input = read_json_input(&input, stdin)?;
                gateway_interaction::GatewayInteractionClient::new(client.transport().clone()).integration_credentials_put(&integration_id, &input)
                    .await
                    .map_err(anyhow::Error::msg)?
            }
        },
        OperationsCommands::Memory { command } => match command {
            MemoryOperationsCommands::Query { query, category } => gateway_interaction::GatewayInteractionClient::new(client.transport().clone()).memory_query_get(query.as_deref(), category.as_deref())
                .await
                .map_err(anyhow::Error::msg)?,
            MemoryOperationsCommands::Store { input } => {
                let input = read_json_input(&input, stdin)?;
                gateway_interaction::GatewayInteractionClient::new(client.transport().clone()).memory_store(&input).await.map_err(anyhow::Error::msg)?
            }
            MemoryOperationsCommands::Delete { key } => {
                gateway_interaction::GatewayInteractionClient::new(client.transport().clone()).memory_delete(&key).await.map_err(anyhow::Error::msg)?
            }
        },
        OperationsCommands::Doctor { command: DoctorOperationsCommands::Get } => {
            gateway_interaction::GatewayInteractionClient::new(client.transport().clone()).doctor_get().await.map_err(anyhow::Error::msg)?
        }
        OperationsCommands::Doctor { command: DoctorOperationsCommands::Post } => {
            gateway_interaction::GatewayInteractionClient::new(client.transport().clone()).doctor_post().await.map_err(anyhow::Error::msg)?
        }
    };

    output::write_json(writer, &response, context.output_format())
}

fn parse_input<T: serde::de::DeserializeOwned>(
    source: &str,
    stdin: &mut impl Read,
    operation: &str,
) -> Result<T> {
    let input = read_json_input(source, stdin)?;
    serde_json::from_value(input).with_context(|| format!("invalid {operation} JSON input"))
}

fn parse_required_value(value: &str) -> Result<String, String> {
    if value.trim().is_empty() {
        return Err("value must not be empty".to_string());
    }
    Ok(value.to_string())
}

fn parse_optional_non_empty(value: &str) -> Result<String, String> {
    parse_required_value(value)
}
