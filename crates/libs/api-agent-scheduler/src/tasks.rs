use vw_api_transport::{common::TimestampMs, id::{IdValidationError, ProjectId, ProjectScope}};
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub use vw_api_acp_model::native_options::AcpNativeSelection;

pub const TASK_MODEL_ACP_NATIVE: &str = "acp://native";

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AgentSchedulerScope(ProjectScope);

pub type AgentSchedulerScopeDto = AgentSchedulerScope;

impl AgentSchedulerScope {
    pub fn new(project_scope: ProjectScope) -> Self {
        Self(project_scope)
    }

    pub fn for_default_tenant(project_id: ProjectId) -> Result<Self, IdValidationError> {
        ProjectScope::for_default_tenant(project_id).map(Self)
    }

    pub fn project_scope(&self) -> &ProjectScope {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentTaskKindDto {
    Finite,
    Infinite,
    DependencyGraph,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentTaskStatusDto {
    Draft,
    Queued,
    Assigned,
    Dispatched,
    Acknowledged,
    Active,
    Running,
    Submitted,
    Revision,
    Blocked,
    Paused,
    Completed,
    Failed,
    Cancelled,
    Archived,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskDependencyNodeDto {
    pub task_id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assigned_to: Option<String>,
    pub status: AgentTaskStatusDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentTaskDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_native_selection: Option<crate::AcpNativeSelection>,
    pub id: String,
    pub title: String,
    pub kind: AgentTaskKindDto,
    pub status: AgentTaskStatusDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assigned_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_room_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delegated_to_team: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_scheduled_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_executed_at: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dag: Vec<TaskDependencyNodeDto>,
    pub created_at_ms: TimestampMs,
    pub updated_at_ms: TimestampMs,
    #[serde(default)]
    pub metadata: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentSchedulerCreateTaskRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_native_selection: Option<crate::AcpNativeSelection>,
    pub task_id: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub generate_task_id: bool,
    pub title: String,
    pub kind: AgentTaskKindDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<AgentTaskStatusDto>,
    pub spec_uri: String,
    pub meta_uri: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assigned_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_room_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delegated_to_team: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_scheduled_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_executed_at: Option<String>,
    #[serde(default)]
    pub metadata: Value,
    pub created_at_ms: TimestampMs,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentSchedulerCreateTaskResponse {
    pub task_id: String,
    pub task: AgentTaskDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskGraphEdgeDto {
    pub predecessor_task_id: String,
    pub successor_task_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerReplaceTaskGraphRequest {
    pub edges: Vec<AgentSchedulerTaskGraphEdgeDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSchedulerTaskGraphReadinessDto {
    Ready,
    WaitingDependencies,
    BlockedByDependency,
    NotQueued,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskGraphTaskDto {
    pub task_id: String,
    pub status: AgentTaskStatusDto,
    pub readiness: AgentSchedulerTaskGraphReadinessDto,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiting_task_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocking_task_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskGraphResponse {
    pub project_id: ProjectId,
    pub edges: Vec<AgentSchedulerTaskGraphEdgeDto>,
    pub tasks: Vec<AgentSchedulerTaskGraphTaskDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRunStatusDto {
    Pending,
    Leased,
    Running,
    Succeeded,
    Failed,
    Cancelled,
    TimedOut,
    Stale,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRunDto {
    pub id: String,
    pub task_id: String,
    pub status: AgentRunStatusDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lease_expires_at_ms: Option<TimestampMs>,
    pub attempt: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at_ms: Option<TimestampMs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at_ms: Option<TimestampMs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_heartbeat_at_ms: Option<TimestampMs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
}

pub(crate) fn validate_native_selection(
    selection: Option<&AcpNativeSelection>,
    source: Option<vw_api_acp_model::acp_model_source::AcpModelSource>,
    has_client_options: bool,
) -> Result<(), &'static str> {
    if let Some(selection) = selection {
        if source != Some(vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal)
            || has_client_options
        {
            return Err("native selection requires cli_local without client model or effort");
        }
        selection.validate().map_err(|_| "invalid acp_native_selection")?;
    }
    Ok(())
}

/// Check task routing before storing a selection. Live option validation belongs to the gateway.
pub fn validate_task_native_selection(
    selection: &AcpNativeSelection,
    model: Option<&str>,
    acp_agent: Option<&str>,
    has_client_effort: bool,
) -> Result<(), &'static str> {
    if model != Some(TASK_MODEL_ACP_NATIVE)
        || acp_agent != Some(selection.backend.as_str())
        || has_client_effort
    {
        return Err("acp_native_selection requires matching acp_agent and acp://native without reasoning_effort");
    }
    selection.validate().map_err(|_| "invalid acp_native_selection")
}
