use crate::domain::{AssigneeId, TaskId, TeamId};
use crate::state_machine::{AgentTaskKind, AgentTaskStatus};
use serde_json::Value;
use vw_api_transport::common::TimestampMs;

#[derive(Debug, Clone, PartialEq)]
pub struct NewAgentTask {
    pub id: TaskId,
    pub title: String,
    pub kind: AgentTaskKind,
    pub status: AgentTaskStatus,
    pub spec_uri: String,
    pub meta_uri: String,
    pub assigned_to: Option<AssigneeId>,
    pub team_id: Option<TeamId>,
    pub room_id: Option<String>,
    pub project_room_id: Option<String>,
    pub delegated_to_team: Option<TeamId>,
    pub schedule: Option<String>,
    pub timezone: Option<String>,
    pub next_scheduled_at: Option<String>,
    pub last_executed_at: Option<String>,
    pub dag: Vec<AgentTaskDagNode>,
    pub metadata: Value,
    pub created_at_ms: TimestampMs,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredAgentTask {
    pub id: TaskId,
    pub title: String,
    pub kind: AgentTaskKind,
    pub status: AgentTaskStatus,
    pub spec_uri: String,
    pub meta_uri: String,
    pub assigned_to: Option<AssigneeId>,
    pub team_id: Option<TeamId>,
    pub room_id: Option<String>,
    pub project_room_id: Option<String>,
    pub delegated_to_team: Option<TeamId>,
    pub schedule: Option<String>,
    pub timezone: Option<String>,
    pub next_scheduled_at: Option<String>,
    pub last_executed_at: Option<String>,
    pub dag: Vec<AgentTaskDagNode>,
    pub metadata: Value,
    pub created_at_ms: TimestampMs,
    pub updated_at_ms: TimestampMs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentTaskDagNode {
    pub task_id: TaskId,
    pub title: String,
    pub depends_on: Vec<TaskId>,
    pub assigned_to: Option<AssigneeId>,
    pub status: AgentTaskStatus,
}
