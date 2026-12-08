use vw_api_agent_scheduler::{AgentSchedulerTaskExecutionDto, AgentSchedulerTaskLogsResponse};

#[derive(Debug, Clone)]
pub enum Event {
    Open(String),
    OpenFromHistory { task_id: String, run_id: String },
    Back,
    Refresh,
    Poll,
    PollLoaded { generation: u64, result: Result<Vec<AgentSchedulerTaskLogsResponse>, String> },
}

#[derive(Default)]
pub struct State {
    pub scope: Option<(String, String, u64)>,
    pub runs: Vec<AgentSchedulerTaskExecutionDto>,
    pub generation: u64,
    pub log_cursor: Option<i64>,
    pub pending_poll: Option<u64>,
}

pub fn is_active(run: &AgentSchedulerTaskExecutionDto) -> bool {
    matches!(run.stage.as_str(), "planning" | "running")
}
