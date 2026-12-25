use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolEventKind {
    Start,
    Update,
    Complete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolCallStatus {
    Running,
    Waiting,
    Completed,
    Failed,
    Denied,
    Cancelled,
    Other(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolEvent {
    pub call_id: String,
    pub name: String,
    pub kind: ToolEventKind,
    pub status: ToolCallStatus,
    pub occurred_ms: u64,
    pub payload: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompactionPhase {
    Started,
    Completed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryPhase {
    Waiting,
    Recovered,
    Stopped,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelRecovery {
    pub attempt: u64,
    /// Zero denotes network reconnection outside the service retry budget.
    pub max_attempts: u64,
    pub wait_ms: u64,
    pub reason: String,
    pub phase: RecoveryPhase,
    pub next_action: String,
}
