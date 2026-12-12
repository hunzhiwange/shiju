use std::path::Path;

use anyhow::{Context, Result, bail};
use cli_command_schema::{self as cli, TaskCommands};
use vw_agent::agent_scheduler::domain::{AgentSchedulerContext, TaskId};
use vw_agent::agent_scheduler::store::AgentSchedulerStore;
use vw_agent::agent_scheduler::task_board::{
    create_native_task, list_native_tasks, load_native_task,
};
use task_types::{Task, TaskExecutorBackend, TaskStatus};
use vw_api_agent_scheduler::AgentSchedulerScope;
use vw_api_transport::ProjectScope;

pub async fn handle_command(project_dir: &str, task_command: TaskCommands) -> Result<()> {
    let project_path = resolve_project_dir(project_dir)?;
    match task_command {
        TaskCommands::Create {
            priority,
            prompt,
            description,
            assignee,
            model,
            executor,
        } => {
            let prompt = prompt.map(|value| value.trim().to_string());
            let description = description.map(|value| value.trim().to_string());

            let mut task_seed = first_non_empty_line(prompt.as_deref().unwrap_or_default());
            if task_seed.is_empty() {
                task_seed =
                    first_non_empty_line(description.as_deref().unwrap_or_default());
            }
            if task_seed.is_empty() {
                bail!(
                    "task content is empty; provide --prompt or --description"
                );
            }

            let mut task = Task::new(priority);

            if let Some(description) = description {
                task.description = description;
            }
            if let Some(assignee) = assignee {
                let assignee = assignee.trim();
                if !assignee.is_empty() {
                    task.assignee = assignee.to_string();
                }
            }
            if let Some(model) = model {
                let model = model.trim();
                if !model.is_empty() {
                    task.model = model.to_string();
                }
            }
            if let Some(executor) = executor {
                let parsed = TaskExecutorBackend::from_id(executor.trim())
                    .with_context(|| {
                        format!(
                            "Invalid --executor value: {} (supported: internal, opencode, claude, codex)",
                            executor
                        )
                    })?;
                task.executor = parsed;
            }

            match prompt {
                Some(prompt) if !prompt.is_empty() => {
                    task.prompt = prompt;
                }
                _ => {
                    task.prompt = first_non_empty_line(&task.description);
                }
            }
            let context = scheduler_context(&project_path).await?;
            let scheduler = AgentSchedulerStore::new();
            let created =
                create_native_task(&scheduler, &context, task)
                    .with_context(|| {
                    format!("Failed to create task in {}", project_path.as_str())
                })?;
            print_task_json(&created)
        }
        TaskCommands::Read { id, status, include_archived, include_deleted, limit } => {
            if let Some(task_id) = id {
                let scheduler = AgentSchedulerStore::new();
                let task_id_value = TaskId::new(task_id.trim())?;
                let context = scheduler_context(&project_path).await?;
                let task = load_native_task(&scheduler, &context, &task_id_value)?
                .with_context(|| {
                    format!(
                        "Task not found in {} with id {}",
                        project_path.as_str(),
                        task_id
                    )
                })?;
                return print_task_json(&task);
            }

            let status_filter = status
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(|value| {
                    TaskStatus::parse_key(value)
                        .with_context(|| format!("Invalid --status value: {value}"))
                })
                .transpose()?;

            let context = scheduler_context(&project_path).await?;
            let scheduler = AgentSchedulerStore::new();
            let mut tasks = list_native_tasks(&scheduler, &context)?;
            tasks.retain(|task| {
                let status_ok = status_filter.is_none_or(|s| task.status == s);
                let archived_ok = include_archived || !task.archived;
                let deleted_ok = include_deleted || !task.deleted;
                status_ok && archived_ok && deleted_ok
            });
            tasks.sort_by(|a, b| {
                b.created_at_ms
                    .cmp(&a.created_at_ms)
                    .then_with(|| a.priority.cmp(&b.priority))
            });
            if tasks.len() > limit {
                tasks.truncate(limit);
            }
            print_tasks_json(&tasks)
        }
    }
}

async fn scheduler_context(path: &str) -> Result<AgentSchedulerContext> {
    let tenant = vw_agent::session::ui_store::current_tenant_scope();
    let directory = Path::new(path);
    let registered = vw_agent::project::list(&tenant).await?.into_iter().find(|project| {
        std::iter::once(&project.worktree).chain(&project.sandboxes).any(|root| {
            Path::new(root).canonicalize().is_ok_and(|root| root == directory)
        })
    });
    let project = match registered {
        Some(project) => project,
        None => vw_agent::project::from_directory(&tenant, directory).await?.0,
    };
    let scope = ProjectScope::new(tenant, project.id.into())?;
    AgentSchedulerContext::new(AgentSchedulerScope::new(scope), directory)
}

fn resolve_project_dir(project_dir: &str) -> Result<String> {
    let trimmed = project_dir.trim();
    if trimmed.is_empty() {
        bail!("--project-dir cannot be empty");
    }
    let path = std::fs::canonicalize(trimmed)
        .with_context(|| format!("Failed to resolve project directory: {trimmed}"))?;
    if !path.is_dir() {
        bail!("project directory is not a folder: {}", path.display());
    }
    Ok(path.to_string_lossy().to_string())
}

fn first_non_empty_line(content: &str) -> String {
    content.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default().to_string()
}

fn print_task_json(task: &Task) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(task)?);
    Ok(())
}

fn print_tasks_json(tasks: &[Task]) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(tasks)?);
    Ok(())
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod lib_tests;

#[cfg(test)]
mod native_task_contract_tests;
