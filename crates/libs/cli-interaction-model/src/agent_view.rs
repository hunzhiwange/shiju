use super::{PermissionMode, UiMessage};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStatus {
    Loading,
    Ready,
    Running,
    Completed,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentMember {
    pub id: String,
    pub session_id: String,
    pub team_id: Option<String>,
    pub name: String,
    pub status: AgentStatus,
    pub messages: Option<Vec<UiMessage>>,
    pub permission_mode: PermissionMode,
    pub queued_input: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgentViewState {
    pub members: Vec<AgentMember>,
    pub viewed_agent_id: Option<String>,
    pub error: Option<String>,
}

impl AgentViewState {
}
