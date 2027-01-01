use vw_api_transport::common::{PaginatedResponse, TimestampMs};
use vw_api_transport::id::{ProjectId, WorktreeId};
use vw_api_session::SessionSummaryDto;
use serde::{Deserialize, Serialize};

pub type TenantScopeDto = vw_api_transport::id::TenantScope;

pub type ProjectScopeDto = vw_api_transport::id::ProjectScope;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    Ready,
    Indexing,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectGitStateDto {
    pub is_repo: bool,
    pub has_uncommitted_changes: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ahead: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behind: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectDto {
    pub id: ProjectId,
    pub name: String,
    pub directory: String,
    pub display_path: String,
    pub status: ProjectStatus,
    pub created_at_ms: TimestampMs,
    pub updated_at_ms: TimestampMs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_branch: Option<String>,
    pub git: ProjectGitStateDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_worktree_id: Option<WorktreeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_count: Option<u32>,
}

pub type ProjectSummaryDto = ProjectDto;
pub type ListProjectsResponse = PaginatedResponse<ProjectSummaryDto>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMetadataResponse {
    pub project: ProjectMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMetadata {
    pub id: ProjectId,
    pub name: String,
    pub directory: String,
    pub created_at_ms: TimestampMs,
    pub updated_at_ms: TimestampMs,
    pub current_branch: Option<String>,
    pub git: ProjectRepository,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectRepository {
    pub is_repo: bool,
}

impl From<ProjectDto> for ProjectMetadata {
    fn from(project: ProjectDto) -> Self {
        Self {
            id: project.id,
            name: project.name,
            directory: project.directory,
            created_at_ms: project.created_at_ms,
            updated_at_ms: project.updated_at_ms,
            current_branch: project.current_branch,
            git: ProjectRepository { is_repo: project.git.is_repo },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ListProjectsRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<ProjectStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolveProjectRequest {
    pub directory: String,
    #[serde(default)]
    pub create_if_missing: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolveProjectResponse {
    pub project: ProjectDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisterWorkProjectRequest {
    pub directory: String,
    #[serde(default)]
    pub priority: crate::WorkProjectPriority,
    pub lead: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_date: Option<chrono::NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<chrono::NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct IconUpdateDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub override_icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CommandsUpdateDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct UpdateProjectRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_worktree_id: Option<WorktreeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconUpdateDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commands: Option<CommandsUpdateDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GetProjectResponse {
    pub project: ProjectDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconUpdateDto>,
    #[serde(default)]
    pub commands: Option<CommandsUpdateDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListProjectSessionsResponse {
    pub items: Vec<SessionSummaryDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ListProjectChangeRecordsRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectChangeRecordDto {
    pub path: String,
    pub patch: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListProjectChangeRecordsResponse {
    pub items: Vec<ProjectChangeRecordDto>,
}
