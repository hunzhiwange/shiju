use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPlanRunRequest {
    pub query: String,
    pub root: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_session_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskPlanRunStatus {
    Running,
    Waiting,
    Completed,
    Blocked,
    Failed,
    Cancelled,
}

impl TaskPlanRunStatus {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Blocked | Self::Failed | Self::Cancelled)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPlanRunStatusResponse {
    pub task_id: String,
    pub status: TaskPlanRunStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_event: Option<TaskPlanRunStreamEventDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TaskPlanRunStreamEventDto {
    PlanningStarted {
        task_id: String,
        plan_dir: String,
        session_id: String,
    },
    SessionDelta {
        task_id: String,
        session_id: String,
        delta: String,
    },
    SessionWaiting {
        task_id: String,
        session_id: String,
        active_descendant_session_ids: Vec<String>,
    },
    PlanCreated {
        task_id: String,
        plan_dir: String,
        plan_md_path: String,
        prompt_md_path: String,
        tasks_json_path: String,
        subtask_count: usize,
        session_id: String,
    },
    BatchStarted {
        task_id: String,
        batch: u32,
        subtask_ids: Vec<String>,
    },
    BatchFinished {
        task_id: String,
        batch: u32,
        subtask_ids: Vec<String>,
        success: bool,
    },
    GoalTurnStarted {
        task_id: String,
        turn: u32,
        session_id: String,
        reason: String,
    },
    GoalEvaluated {
        task_id: String,
        turn: u32,
        achieved: bool,
        reason: String,
        session_id: String,
    },
    SubtaskStarted {
        task_id: String,
        batch: u32,
        subtask_id: String,
        title: String,
        task_file: String,
        session_id: String,
    },
    SubtaskFinished {
        task_id: String,
        batch: u32,
        subtask_id: String,
        title: String,
        task_file: String,
        success: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
        session_id: String,
    },
    Blocked {
        task_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        batch: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subtask_id: Option<String>,
        reason: String,
        session_id: String,
    },
    Finished {
        task_id: String,
        plan_dir: String,
        status: String,
        output: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session_id: Option<String>,
    },
    Error {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        task_id: Option<String>,
        message: String,
    },
    Cancelled {
        task_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session_id: Option<String>,
    },
}
