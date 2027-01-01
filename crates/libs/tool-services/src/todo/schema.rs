use serde::Deserialize;
use todo_types::{de_opt_string_or_number, default_todo_priority, default_todo_status};

pub(super) const TODO_STATUSES: &[&str] =
    &["pending", "in_progress", "blocked", "completed", "cancelled"];

#[derive(Debug, Clone, Deserialize)]
pub(super) struct WriteArgs {
    pub(super) todos: Vec<serde_json::Value>,
    #[serde(default)]
    pub(super) merge: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct TodoPatch {
    #[serde(default, deserialize_with = "de_opt_string_or_number")]
    pub(super) id: Option<String>,
    #[serde(default)]
    pub(super) content: Option<String>,
    #[serde(default)]
    pub(super) status: Option<String>,
    #[serde(default)]
    pub(super) priority: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct TodoInput {
    pub(super) content: String,
    #[serde(default = "default_todo_status")]
    pub(super) status: String,
    #[serde(default = "default_todo_priority")]
    pub(super) priority: String,
    #[serde(default, deserialize_with = "de_opt_string_or_number")]
    pub(super) id: Option<String>,
}
