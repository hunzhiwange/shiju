use std::io::{Read, Write};

use anyhow::{Context, Result};
use clap::Subcommand;
use serde::Deserialize;
use serde_json::json;
use vw_api_file::file::{CopyFileRequest, DeleteFileRequest, MoveFileRequest};
use vw_api_git::{GitCommandRequest, GitCommitRequest, GitMergeRequest};

use cli_api_core::context::ApiContext;
use cli_api_core::input::read_json_input;
use cli_api_core::output;

#[derive(Subcommand, Debug)]
pub enum WorkspaceCommands {
    FindText {
        #[arg(value_parser = parse_required_value)]
        pattern: String,
    },
    FindFile {
        #[arg(value_parser = parse_required_value)]
        query: String,
        #[arg(long)]
        dirs: Option<bool>,
        #[arg(long = "type", value_parser = parse_required_value)]
        entry_type: Option<String>,
        #[arg(long)]
        limit: Option<usize>,
    },
    List {
        path: String,
    },
    Content {
        #[arg(value_parser = parse_required_value)]
        path: String,
    },
    Status,
    Read {
        #[arg(long, value_parser = parse_required_value)]
        input: String,
    },
    Write {
        #[arg(long, value_parser = parse_required_value)]
        input: String,
    },
    Move {
        #[arg(long, value_parser = parse_required_value)]
        input: String,
    },
    Copy {
        #[arg(long, value_parser = parse_required_value)]
        input: String,
    },
    Delete {
        #[arg(long, value_parser = parse_required_value)]
        input: String,
    },
    Git {
        #[command(subcommand)]
        command: WorkspaceGitCommands,
    },
}

#[derive(Subcommand, Debug)]
pub enum WorkspaceGitCommands {
    Commit {
        #[arg(long, value_parser = parse_required_value)]
        input: String,
    },
    Command {
        #[arg(long, value_parser = parse_required_value)]
        input: String,
    },
    Merge {
        #[arg(long, value_parser = parse_required_value)]
        input: String,
    },
}

#[derive(Debug, Deserialize)]
struct DirectoryReadInput {
    #[serde(default)]
    directory: Option<String>,
    #[serde(default)]
    agent_key: Option<String>,
    path: String,
}

#[derive(Debug, Deserialize)]
struct DirectoryWriteInput {
    #[serde(default)]
    directory: Option<String>,
    #[serde(default)]
    agent_key: Option<String>,
    path: String,
    content: String,
    #[serde(default)]
    create_if_missing: bool,
}

pub async fn run<R: Read, W: Write>(
    command: WorkspaceCommands,
    context: &ApiContext,
    yes: bool,
    stdin: &mut R,
    writer: &mut W,
) -> Result<()> {
    let client = context.client();
    let response = match command {
        WorkspaceCommands::FindText { pattern } => client
            .file_find_text_in_directory(context.directory(), &pattern)
            .await
            .map_err(anyhow::Error::msg)?,
        WorkspaceCommands::FindFile { query, dirs, entry_type, limit } => client
            .file_find_in_directory(context.directory(), &query, dirs, entry_type.as_deref(), limit)
            .await
            .map_err(anyhow::Error::msg)?,
        WorkspaceCommands::List { path } => client
            .directory_file_list(context.directory(), &path)
            .await
            .map_err(anyhow::Error::msg)?,
        WorkspaceCommands::Content { path } => client
            .file_content_in_directory(context.directory(), &path)
            .await
            .map_err(anyhow::Error::msg)?,
        WorkspaceCommands::Status => client
            .file_status_in_directory(context.directory())
            .await
            .map_err(anyhow::Error::msg)?,
        WorkspaceCommands::Read { input } => {
            let request = parse_input::<DirectoryReadInput>(&input, stdin, "workspace read")?;
            let directory = request.directory.as_deref().or(context.directory());
            json!(
                client
                    .file_read_in_directory(directory, request.agent_key.as_deref(), &request.path)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        WorkspaceCommands::Write { input } => {
            let request = parse_input::<DirectoryWriteInput>(&input, stdin, "workspace write")?;
            let directory = request.directory.as_deref().or(context.directory());
            cli_api_core::ensure_confirmed(
                yes,
                &format!("write file '{}' in workspace '{}'", request.path, workspace(directory)),
            )?;
            json!(
                client
                    .file_write_in_directory(
                        directory,
                        request.agent_key.as_deref(),
                        &request.path,
                        &request.content,
                        request.create_if_missing,
                    )
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        WorkspaceCommands::Move { input } => {
            let request = parse_input::<MoveFileRequest>(&input, stdin, "workspace move")?;
            cli_api_core::ensure_confirmed(
                yes,
                &format!(
                    "move '{}' to '{}' in {}",
                    request.from_path,
                    request.to_path,
                    project_workspace(
                        &request.project_id.0,
                        request.worktree_id.as_ref().map(|worktree_id| worktree_id.0.as_str())
                    )
                ),
            )?;
            json!(client.file_move(&request).await.map_err(anyhow::Error::msg)?)
        }
        WorkspaceCommands::Copy { input } => {
            let request = parse_input::<CopyFileRequest>(&input, stdin, "workspace copy")?;
            cli_api_core::ensure_confirmed(
                yes,
                &format!(
                    "copy '{}' to '{}' in {}",
                    request.from_path,
                    request.to_path,
                    project_workspace(
                        &request.project_id.0,
                        request.worktree_id.as_ref().map(|worktree_id| worktree_id.0.as_str())
                    )
                ),
            )?;
            json!(client.file_copy(&request).await.map_err(anyhow::Error::msg)?)
        }
        WorkspaceCommands::Delete { input } => {
            let request = parse_input::<DeleteFileRequest>(&input, stdin, "workspace delete")?;
            cli_api_core::ensure_confirmed(
                yes,
                &format!(
                    "delete '{}' in {}",
                    request.path,
                    project_workspace(
                        &request.project_id.0,
                        request.worktree_id.as_ref().map(|worktree_id| worktree_id.0.as_str())
                    )
                ),
            )?;
            json!(client.file_delete(&request).await.map_err(anyhow::Error::msg)?)
        }
        WorkspaceCommands::Git { command } => match command {
            WorkspaceGitCommands::Commit { input } => {
                let request = parse_input::<GitCommitRequest>(&input, stdin, "git commit")?;
                cli_api_core::ensure_confirmed(
                    yes,
                    &format!(
                        "commit changes in {}",
                        project_workspace(
                            &request.project_id.0,
                            request.worktree_id.as_ref().map(|worktree_id| worktree_id.0.as_str())
                        )
                    ),
                )?;
                json!(gateway_project::GatewayProjectClient::new(client.transport().clone()).git_commit(&request).await.map_err(anyhow::Error::msg)?)
            }
            WorkspaceGitCommands::Command { input } => {
                let request = parse_input::<GitCommandRequest>(&input, stdin, "git command")?;
                cli_api_core::ensure_confirmed(
                    yes,
                    &format!(
                        "run git command '{}' in workspace '{}'",
                        request.args.join(" "),
                        request.directory
                    ),
                )?;
                json!(gateway_project::GatewayProjectClient::new(client.transport().clone()).git_command(&request).await.map_err(anyhow::Error::msg)?)
            }
            WorkspaceGitCommands::Merge { input } => {
                let request = parse_input::<GitMergeRequest>(&input, stdin, "git merge")?;
                cli_api_core::ensure_confirmed(
                    yes,
                    &format!(
                        "merge '{}' into '{}' in project '{}'",
                        request.source_branch, request.target_branch, request.project_id.0
                    ),
                )?;
                json!(gateway_project::GatewayProjectClient::new(client.transport().clone()).git_merge(&request).await.map_err(anyhow::Error::msg)?)
            }
        },
    };

    output::write_json(writer, &response, context.output_format())
}

fn parse_input<T: serde::de::DeserializeOwned>(
    source: &str,
    stdin: &mut impl Read,
    operation: &str,
) -> Result<T> {
    serde_json::from_value(read_json_input(source, stdin)?)
        .with_context(|| format!("invalid {operation} JSON input"))
}

fn workspace(directory: Option<&str>) -> &str {
    directory.unwrap_or("Gateway default")
}

fn project_workspace(project_id: &str, worktree_id: Option<&str>) -> String {
    match worktree_id {
        Some(worktree_id) => format!("project '{project_id}' worktree '{worktree_id}'"),
        None => format!("project '{project_id}'"),
    }
}

fn parse_required_value(value: &str) -> Result<String, String> {
    if value.trim().is_empty() {
        return Err("value must not be empty".to_string());
    }
    Ok(value.to_string())
}
