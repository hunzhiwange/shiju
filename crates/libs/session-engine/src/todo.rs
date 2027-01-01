use agent_bus as bus;
use agent_project::instance;
use agent_storage as storage;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fmt;
use vw_api_session::session::GatewaySessionTodoItem as Info;
use vw_api_todo::todo::{TodoPriority, TodoStatus};

pub mod event {
    use agent_bus as bus;

    pub const UPDATED: bus::Definition = bus::Definition { r#type: "todo.updated" };
}

#[derive(Debug)]
pub enum Error {
    Storage(storage::Error),
    Json(serde_json::Error),
    Other(anyhow::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Storage(e) => write!(f, "{}", e),
            Error::Json(e) => write!(f, "{}", e),
            Error::Other(e) => write!(f, "{}", e),
        }
    }
}

impl std::error::Error for Error {}

impl From<storage::Error> for Error {
    fn from(value: storage::Error) -> Self {
        Error::Storage(value)
    }
}

impl From<serde_json::Error> for Error {
    fn from(value: serde_json::Error) -> Self {
        Error::Json(value)
    }
}

impl From<anyhow::Error> for Error {
    fn from(value: anyhow::Error) -> Self {
        Error::Other(value)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInput {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub todos: Vec<Info>,
}

fn todo_status_to_str(status: &TodoStatus) -> &'static str {
    match status {
        TodoStatus::Pending => "pending",
        TodoStatus::InProgress => "in_progress",
        TodoStatus::Blocked => "blocked",
        TodoStatus::Completed => "completed",
        TodoStatus::Cancelled => "cancelled",
    }
}

fn todo_priority_to_str(priority: &TodoPriority) -> &'static str {
    match priority {
        TodoPriority::Low => "low",
        TodoPriority::Medium => "medium",
        TodoPriority::High => "high",
    }
}

fn todo_status_from_str(status: &str) -> TodoStatus {
    match status {
        "completed" => TodoStatus::Completed,
        "in_progress" => TodoStatus::InProgress,
        "blocked" => TodoStatus::Blocked,
        "cancelled" => TodoStatus::Cancelled,
        _ => TodoStatus::Pending,
    }
}

fn todo_priority_from_str(priority: &str) -> TodoPriority {
    match priority {
        "low" => TodoPriority::Low,
        "high" => TodoPriority::High,
        _ => TodoPriority::Medium,
    }
}

fn instance_directory_opt() -> Option<String> {
    let d = instance::directory();
    if d.is_empty() { None } else { Some(d) }
}

#[cfg(not(target_arch = "wasm32"))]
fn map_tool_todos_to_gateway(todos: Vec<tool_services::todo::Todo>) -> Vec<Info> {
    todos
        .into_iter()
        .map(|todo| Info {
            id: todo.id,
            content: todo.content,
            status: todo_status_from_str(&todo.status),
            priority: todo_priority_from_str(&todo.priority),
        })
        .collect()
}

pub async fn update(input: UpdateInput) -> Result<(), Error> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let tool_todos = input
            .todos
            .iter()
            .map(|todo| tool_services::todo::Todo {
                content: todo.content.clone(),
                status: todo_status_to_str(&todo.status).to_string(),
                priority: todo_priority_to_str(&todo.priority).to_string(),
                id: todo.id.clone(),
            })
            .collect::<Vec<_>>();
        tool_services::todo::write_session_todos(&input.session_id, tool_todos)?;
    }

    #[cfg(target_arch = "wasm32")]
    {
        storage::write(&["todo", &input.session_id], &input.todos).await?;
    }

    let _ = bus::publish(
        event::UPDATED,
        json!({ "sessionID": input.session_id, "todos": input.todos }),
        instance_directory_opt(),
    );
    Ok(())
}

pub async fn get(session_id: &str) -> Vec<Info> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        map_tool_todos_to_gateway(tool_services::todo::read_session_todos(
            session_id,
        ))
    }

    #[cfg(target_arch = "wasm32")]
    {
        storage::read::<Vec<Info>>(&["todo", session_id]).await.unwrap_or_default()
    }
}
#[cfg(test)]
#[path = "todo_tests.rs"]
mod todo_tests;
