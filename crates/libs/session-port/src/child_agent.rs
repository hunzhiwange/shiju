use serde::{Deserialize, Serialize};
use serde_json::Value;
use config_agent::DelegateCapabilityPolicy;
use std::{future::Future, pin::Pin};

#[derive(Debug, Clone)]
pub struct ChildAgentRunInput {
    pub parent_session_id: String,
    pub directory: String,
    pub agent_key: String,
    pub model: Option<String>,
    pub prompt: String,
    pub context: Vec<Value>,
    pub allowed_tools: Vec<String>,
    pub default_allowed_skills: Vec<String>,
    pub skill_policy: DelegateCapabilityPolicy,
    pub trusted_user_selected_skills: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChildAgentTerminalState {
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildAgentRunResult {
    pub child_session_id: String,
    pub terminal_state: ChildAgentTerminalState,
    pub output: Option<String>,
    pub error: Option<String>,
}

type ChildExecution = Pin<Box<dyn Future<Output = anyhow::Result<ChildAgentRunResult>> + Send>>;
pub type ChildFollowupScope = Box<dyn FnOnce(ChildExecution) -> ChildExecution + Send>;

pub struct ChildAgentFollowup {
    pub prompt: String,
    pub scope: Option<ChildFollowupScope>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChildAgentTaskState {
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl ChildAgentTaskState {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChildAgentTaskSnapshot {
    pub parent_session_id: String,
    pub child_session_id: String,
    pub agent: String,
    pub task: String,
    pub turn: u64,
    pub state: ChildAgentTaskState,
    pub output: Option<String>,
    pub error: Option<String>,
    pub created_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_ms: Option<u64>,
    pub updated_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitCondition {
    Any,
    All,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildAgentWaitOutcome {
    pub tasks: Vec<ChildAgentTaskSnapshot>,
    pub timed_out: bool,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ForkTurns {
    #[default]
    All,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum TeamMessageKind {
    Message,
    Handoff,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TeamMessage {
    pub id: String,
    pub sender_session: String,
    pub recipient_session: String,
    pub turn: u64,
    pub kind: TeamMessageKind,
    pub payload: String,
    pub sequence: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TeamActivity {
    Message,
    Result,
    Cancelled,
    TimedOut,
}
