use std::io::{Read, Write};

use anyhow::{Context, Result};
use clap::Subcommand;
use serde_json::json;
use vw_api_agent_scheduler::{
    AgentSchedulerBulkCommandRequest, AgentSchedulerCommandRequest,
    AgentSchedulerCreateTaskRequest, AgentSchedulerLegacyImportRequest,
    AgentSchedulerOutboxDrainRequest, AgentSchedulerScopeDto,
    AgentSchedulerTaskMetadataUpdateRequest, AgentSchedulerWakeRequest,
};
use {
    vw_api_transport::id::ProjectId,
    vw_api_transport::id::ProjectScope,
};

use cli_api_core::context::ApiContext;
use cli_api_core::input::read_json_input;
use cli_api_core::output;

#[derive(Subcommand, Debug)]
pub enum SchedulerCommands {
    Workflow {
        #[arg(value_parser = required)]
        project_id: String,
    },
    Tasks {
        #[arg(value_parser = required)]
        project_id: String,
    },
    Create {
        #[arg(value_parser = required)]
        project_id: String,
        #[arg(long, value_parser = required)]
        input: String,
    },
    Command {
        #[arg(value_parser = required)]
        project_id: String,
        #[arg(long, value_parser = required)]
        input: String,
    },
    Bulk {
        #[arg(value_parser = required)]
        project_id: String,
        #[arg(long, value_parser = required)]
        input: String,
    },
    Metadata {
        #[arg(value_parser = required)]
        project_id: String,
        #[arg(value_parser = required)]
        task_id: String,
        #[arg(long, value_parser = required)]
        input: String,
    },
    Import {
        #[arg(value_parser = required)]
        project_id: String,
        #[arg(long, value_parser = required)]
        input: String,
    },
    Logs {
        #[arg(value_parser = required)]
        project_id: String,
        #[arg(value_parser = required)]
        task_id: String,
    },
    Artifacts {
        #[arg(value_parser = required)]
        project_id: String,
        #[arg(value_parser = required)]
        task_id: String,
    },
    Events {
        #[arg(value_parser = required)]
        project_id: String,
        #[arg(long)]
        after_cursor: Option<i64>,
    },
    Wake {
        #[arg(value_parser = required)]
        project_id: String,
        #[arg(long, value_parser = required)]
        input: String,
    },
    Drain {
        #[arg(value_parser = required)]
        project_id: String,
        #[arg(long, value_parser = required)]
        input: String,
    },
}

impl SchedulerCommands {
    pub fn dangerous_operation(&self) -> Option<String> {
        match self {
            Self::Create { project_id, .. } => {
                Some(format!("create scheduler task in project '{project_id}'"))
            }
            Self::Command { project_id, .. } => {
                Some(format!("send scheduler command in project '{project_id}'"))
            }
            Self::Bulk { project_id, .. } => {
                Some(format!("send scheduler bulk commands in project '{project_id}'"))
            }
            Self::Metadata { project_id, task_id, .. } => {
                Some(format!("update scheduler task '{task_id}' in project '{project_id}'"))
            }
            Self::Import { project_id, .. } => {
                Some(format!("import scheduler tasks in project '{project_id}'"))
            }
            Self::Wake { project_id, .. } => {
                Some(format!("wake scheduler in project '{project_id}'"))
            }
            Self::Drain { project_id, .. } => {
                Some(format!("drain scheduler outbox in project '{project_id}'"))
            }
            Self::Workflow { .. }
            | Self::Tasks { .. }
            | Self::Logs { .. }
            | Self::Artifacts { .. }
            | Self::Events { .. } => None,
        }
    }
}

pub async fn run(
    command: SchedulerCommands,
    context: &ApiContext,
    stdin: &mut impl Read,
    writer: &mut impl Write,
) -> Result<()> {
    let client = context.client();
    let response = match command {
        SchedulerCommands::Workflow { project_id } => {
            json!(
                gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                    .agent_scheduler_workflow(&scope(context, project_id)?)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        SchedulerCommands::Tasks { project_id } => {
            json!(
                gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                    .agent_scheduler_status(&scope(context, project_id)?)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        SchedulerCommands::Create { project_id, input } => {
            let request = parse::<AgentSchedulerCreateTaskRequest>(&input, stdin, "create")?;
            json!(
                gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                    .agent_scheduler_create_task(&scope(context, project_id)?, &request)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        SchedulerCommands::Command { project_id, input } => {
            let request = parse::<AgentSchedulerCommandRequest>(&input, stdin, "command")?;
            json!(
                gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                    .agent_scheduler_command(&scope(context, project_id)?, &request)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        SchedulerCommands::Bulk { project_id, input } => {
            let request = parse::<AgentSchedulerBulkCommandRequest>(&input, stdin, "bulk command")?;
            json!(
                gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                    .agent_scheduler_bulk_command(&scope(context, project_id)?, &request)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        SchedulerCommands::Metadata { project_id, task_id, input } => {
            let request =
                parse::<AgentSchedulerTaskMetadataUpdateRequest>(&input, stdin, "metadata")?;
            json!(
                gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                    .agent_scheduler_update_task_metadata(
                        &scope(context, project_id)?,
                        &task_id,
                        &request
                    )
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        SchedulerCommands::Import { project_id, input } => {
            let request =
                parse::<AgentSchedulerLegacyImportRequest>(&input, stdin, "legacy import")?;
            json!(
                gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                    .agent_scheduler_import_legacy_tasks(&scope(context, project_id)?, &request)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        SchedulerCommands::Logs { project_id, task_id } => {
            json!(
                gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                    .agent_scheduler_logs(&scope(context, project_id)?, &task_id)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        SchedulerCommands::Artifacts { project_id, task_id } => {
            json!(
                gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                    .agent_scheduler_artifacts(&scope(context, project_id)?, &task_id)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        SchedulerCommands::Events { project_id, after_cursor } => {
            json!(
                gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                    .agent_scheduler_events(&scope(context, project_id)?, after_cursor)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        SchedulerCommands::Wake { project_id, input } => {
            let request = parse::<AgentSchedulerWakeRequest>(&input, stdin, "wake")?;
            json!(
                gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                    .agent_scheduler_wake(&scope(context, project_id)?, &request)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        SchedulerCommands::Drain { project_id, input } => {
            let request = parse::<AgentSchedulerOutboxDrainRequest>(&input, stdin, "outbox drain")?;
            json!(
                gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                    .agent_scheduler_drain_outbox(&scope(context, project_id)?, &request)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
    };
    output::write_json(writer, &response, context.output_format())
}

fn scope(context: &ApiContext, project_id: String) -> Result<AgentSchedulerScopeDto> {
    let project_scope = ProjectScope::new(
        context.client().endpoint().tenant_scope().clone(),
        ProjectId::from(project_id),
    )
    .context("invalid scheduler project scope")?;
    Ok(AgentSchedulerScopeDto::new(project_scope))
}

fn parse<T: serde::de::DeserializeOwned>(
    source: &str,
    stdin: &mut impl Read,
    operation: &str,
) -> Result<T> {
    serde_json::from_value(read_json_input(source, stdin)?)
        .with_context(|| format!("invalid scheduler {operation} JSON input"))
}

fn required(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("value must not be empty".to_string());
    }
    Ok(value.to_string())
}
