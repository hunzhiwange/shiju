use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const MAX_TASK_SESSION_WAIT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskSessionState {
    Queued,
    Running,
    Succeeded,
    Failed,
}

impl TaskSessionState {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskSessionSnapshot {
    pub parent_session_id: String,
    pub task_session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub state: TaskSessionState,
    pub error: Option<String>,
    pub created_ms: u64,
    pub updated_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskSessionWaitCondition {
    Any,
    All,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskSessionWaitOutcome {
    pub tasks: Vec<TaskSessionSnapshot>,
    pub timed_out: bool,
}
