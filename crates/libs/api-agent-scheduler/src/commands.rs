use crate::{AgentTaskStatusDto, AgentEventKindDto, AgentOutboxMessageDto};
use vw_api_chat_identity::ReasoningEffortDto;
use vw_api_transport::{common::TimestampMs, id::{ProjectId, TaskId}};
use vw_api_task::{TaskPoolWorkflowSnapshotDto, TaskPoolWorkflowStatusCategoryDto};
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::Value;
use std::collections::BTreeMap;

fn deserialize_optional_reasoning_effort<'de, D>(
    deserializer: D,
) -> Result<Option<ReasoningEffortDto>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<String>::deserialize(deserializer)?;
    value
        .map(|value| match value.as_str() {
            "none" => Ok(ReasoningEffortDto::None),
            "minimal" => Ok(ReasoningEffortDto::Minimal),
            "low" => Ok(ReasoningEffortDto::Low),
            "medium" => Ok(ReasoningEffortDto::Medium),
            "high" => Ok(ReasoningEffortDto::High),
            "xhigh" => Ok(ReasoningEffortDto::Xhigh),
            "max" => Ok(ReasoningEffortDto::Max),
            _ => Err(de::Error::custom(format!("invalid reasoning_effort value: {value}"))),
        })
        .transpose()
}

/// Agent Scheduler 桌面任务板命令类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSchedulerCommandKindDto {
    Start,
    Retry,
    Pause,
    Resume,
    Cancel,
    Archive,
    Promote,
    Merge,
    Move,
    UpdateMetadata,
    SetAssignee,
    UpdateDetails,
    SoftDelete,
    Restore,
    ImportLegacyTask,
}

/// Agent Scheduler 桌面任务板命令请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerCommandRequest {
    pub task_id: TaskId,
    pub command: AgentSchedulerCommandKindDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_concurrent: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "AgentSchedulerCommandPayloadDto::is_empty")]
    pub payload: AgentSchedulerCommandPayloadDto,
}

/// Agent Scheduler 桌面任务板命令的可选载荷。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerCommandPayloadDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_task: Option<AgentSchedulerMoveTaskPayloadDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_update: Option<AgentSchedulerTaskMetadataPatchDto>,
    /// An empty string clears the task assignee.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_update: Option<AgentSchedulerTaskBoardDetailUpdate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_import: Option<AgentSchedulerLegacyTaskImportDto>,
    /// Restore the archive flag only. Soft-deleted tasks need a separate restore.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub restore_archive_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<Value>,
}

impl AgentSchedulerCommandPayloadDto {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// Task detail fields accepted by the bulk command endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "field", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentSchedulerTaskBoardDetailUpdate {
    StartDate { date: Option<String> },
    DueDate { date: Option<String> },
    Parent { parent_task_id: Option<String> },
    AppendPropertyItem { field_id: String, item: String },
}

/// 移动任务到目标任务板状态的 command 载荷。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerMoveTaskPayloadDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_status_key: Option<String>,
    pub to_status_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_status: Option<AgentTaskStatusDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_no: Option<i64>,
}

/// 任务元数据与任务板字段 patch。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskMetadataPatchDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_color: Option<AgentSchedulerTaskTitleColorChange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_type: Option<AgentSchedulerTaskType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<AgentTaskStatusDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_no: Option<i64>,
    /// Only applicable to independent scheduler tasks. Workflow steps own task-pool routing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_agent: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_optional_reasoning_effort"
    )]
    pub reasoning_effort: Option<ReasoningEffortDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_source_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_target_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_worktree_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_worktree_slot_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_worktree_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_category: Option<TaskPoolWorkflowStatusCategoryDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_merge: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub metadata_remove_keys: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<AgentSchedulerTaskResolution>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub label_changes: BTreeMap<String, bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub module_changes: BTreeMap<String, bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub affected_version_selection: Option<AgentSchedulerTaskReleaseSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_selection: Option<AgentSchedulerTaskReleaseSelection>,
    /// A null value removes only the property at that ID.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub property_changes: AgentSchedulerTaskPropertyChanges,
}

pub const TASK_TITLE_COLOR_METADATA_KEY: &str = "task_board.title_color";

/// Set an RGB title color or restore the default theme color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", content = "color", rename_all = "snake_case")]
pub enum AgentSchedulerTaskTitleColorChange {
    Set([u8; 3]),
    Clear,
}

/// 旧桌面任务导入项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerLegacyTaskImportDto {
    pub task_id: TaskId,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<AgentTaskStatusDto>,
    #[serde(default)]
    pub priority: u32,
    #[serde(default)]
    pub order_no: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_agent: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_optional_reasoning_effort"
    )]
    pub reasoning_effort: Option<ReasoningEffortDto>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow_id: Option<String>,
    #[serde(default)]
    pub metadata: Value,
    pub created_at_ms: TimestampMs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_ms: Option<TimestampMs>,
}

/// Structured inputs for a stage action command or projection.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerStageActionInputsDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow_uuid: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parameters: BTreeMap<String, Value>,
}

impl AgentSchedulerStageActionInputsDto {
    pub fn is_empty(&self) -> bool {
        self.workflow_uuid.is_none() && self.parameters.is_empty()
    }
}

/// Stage action result kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSchedulerStageActionOutcomeDto {
    Success,
    Failure,
    Retry,
    Blocked,
}

/// Agent Scheduler 任务工作区上下文。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerWorkspaceContextDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_id: Option<String>,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

/// Agent Scheduler 桌面任务板任务快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskBoardTaskDto {
    pub project_id: ProjectId,
    pub task_id: TaskId,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub status_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<AgentTaskStatusDto>,
    pub priority: u32,
    pub order_no: i64,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<ReasoningEffortDto>,
    pub prompt: String,
    pub retry_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_stage: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<AgentSchedulerWorkspaceContextDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_source_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_target_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_worktree_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_worktree_slot_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_worktree_branch: Option<String>,
    #[serde(default, skip_serializing_if = "AgentSchedulerTaskBoardTaskReadModelDto::is_empty")]
    pub read_model: AgentSchedulerTaskBoardTaskReadModelDto,
    pub updated_at_ms: TimestampMs,
}

/// 单个任务面向薄客户端的展示投影。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskBoardTaskReadModelDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follower_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at_ms: Option<TimestampMs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pull_requests: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtask_phase: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assigned_team: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatch_blocker: Option<AgentSchedulerDispatchBlockerDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_color: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow_id: Option<String>,
    #[serde(default)]
    pub task_type: AgentSchedulerTaskType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_category: Option<TaskPoolWorkflowStatusCategoryDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_label: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resolved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<AgentSchedulerTaskResolution>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at_ms: Option<TimestampMs>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub label_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub module_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affected_version_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub release_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: AgentSchedulerTaskPropertyValues,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AgentSchedulerDispatchBlockerDto {
    ExplicitDependency { task_ids: Vec<String> },
    SubtaskPhase { phase: u16, task_ids: Vec<String> },
}

impl AgentSchedulerTaskBoardTaskReadModelDto {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// Agent Scheduler 桌面任务板状态响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskBoardStatusResponse {
    pub project_id: ProjectId,
    #[serde(
        default,
        skip_serializing_if = "AgentSchedulerTaskBoardSnapshotReadModelDto::is_empty"
    )]
    pub read_model: AgentSchedulerTaskBoardSnapshotReadModelDto,
    pub tasks: Vec<AgentSchedulerTaskBoardTaskDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerProjectProgressHistory {
    pub points: Vec<AgentSchedulerProjectProgressPoint>,
    pub estimated_completion_day_ms: Option<TimestampMs>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerProjectProgressPoint {
    /// The report's calendar date, encoded as midnight UTC.
    pub day_ms: TimestampMs,
    pub scope: usize,
    pub started: usize,
    pub completed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerWorkProjectSnapshotDto {
    pub project_id: ProjectId,
    pub directory: String,
    pub name: Option<String>,
    pub snapshot: Option<AgentSchedulerTaskBoardStatusResponse>,
}

/// 任务板快照级展示投影。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskBoardSnapshotReadModelDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewer_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub archived_tasks: Vec<AgentSchedulerTaskBoardTaskDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_progress: Option<AgentSchedulerProjectProgress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<TaskPoolWorkflowSnapshotDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<AgentSchedulerTaskLabelDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modules: Vec<AgentSchedulerTaskModuleDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub releases: Vec<AgentSchedulerTaskReleaseDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<AgentSchedulerTaskPropertyDto>,
}

/// 项目任务池的当前进度，由网关从任务及工作流状态计算。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSchedulerProjectProgress {
    Planned,
    InProgress,
    Paused,
    Completed,
    Cancelled,
}

impl AgentSchedulerProjectProgress {
    pub const ALL: [Self; 5] =
        [Self::Planned, Self::InProgress, Self::Paused, Self::Completed, Self::Cancelled];

    pub fn key(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::InProgress => "in_progress",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }
}

impl AgentSchedulerTaskBoardSnapshotReadModelDto {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

pub const TASK_PROPERTY_VALUES_METADATA_KEY: &str = "task_board.property_values";

pub type AgentSchedulerTaskPropertyValues = BTreeMap<String, AgentSchedulerTaskPropertyValue>;
pub type AgentSchedulerTaskPropertyChanges = BTreeMap<String, Option<AgentSchedulerTaskPropertyValue>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSchedulerTaskPropertyKind {
    SingleSelect,
    Date,
    Text,
    Number,
    MultiSelect,
    Checkbox,
    Link,
    Member,
    MultiMember,
    TextList,
    LinkList,
}

impl AgentSchedulerTaskPropertyKind {
    pub fn has_options(self) -> bool {
        matches!(self, Self::SingleSelect | Self::MultiSelect)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum AgentSchedulerTaskPropertyValue {
    SingleSelect(String),
    Date(String),
    Text(String),
    Number(String),
    MultiSelect(Vec<String>),
    Checkbox(bool),
    Link(String),
    Member(String),
    MultiMember(Vec<String>),
    TextList(Vec<String>),
    LinkList(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskPropertyOption {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default)]
    pub archived: bool,
}

/// Older clients supply an option name as a string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AgentSchedulerTaskPropertyOptionInput {
    Name(String),
    Colored { name: String, color: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskPropertyOptionChange {
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default)]
    pub archive: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSchedulerTaskPropertyIcon {
    #[default]
    Sliders,
    Star,
    Person,
    Calendar,
    Check,
    Chart,
    Link,
    Clock,
    List,
    Globe,
    Shield,
    Box,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskPropertyDto {
    pub id: String,
    pub name: String,
    pub kind: AgentSchedulerTaskPropertyKind,
    #[serde(default)]
    pub icon: AgentSchedulerTaskPropertyIcon,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<AgentSchedulerTaskPropertyOption>,
    #[serde(default)]
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum AgentSchedulerTaskPropertyMutation {
    Create {
        name: String,
        kind: AgentSchedulerTaskPropertyKind,
        #[serde(default)]
        icon: AgentSchedulerTaskPropertyIcon,
        #[serde(default)]
        description: String,
        #[serde(default)]
        options: Vec<AgentSchedulerTaskPropertyOptionInput>,
    },
    Update {
        id: String,
        name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<AgentSchedulerTaskPropertyIcon>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
        #[serde(default)]
        new_options: Vec<AgentSchedulerTaskPropertyOptionInput>,
        #[serde(default)]
        option_changes: BTreeMap<String, AgentSchedulerTaskPropertyOptionChange>,
    },
    Archive { id: String },
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSchedulerTaskResolution {
    Resolved,
    #[default]
    Unresolved,
    ConvertedToRequirement,
    Duplicate,
    CannotReproduce,
    WontFix,
    NeedsDiscussion,
    DifficultToResolve,
    CannotResolve,
    PendingObservation,
    UnderObservation,
}

impl From<bool> for AgentSchedulerTaskResolution {
    fn from(resolved: bool) -> Self {
        if resolved { Self::Resolved } else { Self::Unresolved }
    }
}

pub const TASK_RESOLUTION_METADATA_KEY: &str = "task_board.resolution";
pub const TASK_RESOLVED_METADATA_KEY: &str = "task_board.resolved";
pub const TASK_RESOLVED_AT_METADATA_KEY: &str = "task_board.resolved_at_ms";

/// A task's classification in the task pool, ordered for display and sorting.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSchedulerTaskType {
    #[default]
    Task,
    Requirement,
    Story,
    ProductionBug,
    DevelopmentBug,
    Architecture,
    Design,
    Backend,
    Frontend,
    Database,
    Refactor,
    CodeReview,
    Testing,
    Implementation,
    Release,
    Rollback,
    Operations,
    Documentation,
    Meeting,
    Sharing,
    Announcement,
    Notification,
    Blog,
}

impl AgentSchedulerTaskType {
    pub const ALL: [Self; 23] = [
        Self::Task,
        Self::Requirement,
        Self::Story,
        Self::ProductionBug,
        Self::DevelopmentBug,
        Self::Architecture,
        Self::Design,
        Self::Backend,
        Self::Frontend,
        Self::Database,
        Self::Refactor,
        Self::CodeReview,
        Self::Testing,
        Self::Implementation,
        Self::Release,
        Self::Rollback,
        Self::Operations,
        Self::Documentation,
        Self::Meeting,
        Self::Sharing,
        Self::Announcement,
        Self::Notification,
        Self::Blog,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Requirement => "requirement",
            Self::Story => "story",
            Self::ProductionBug => "production_bug",
            Self::DevelopmentBug => "development_bug",
            Self::Architecture => "architecture",
            Self::Design => "design",
            Self::Backend => "backend",
            Self::Frontend => "frontend",
            Self::Database => "database",
            Self::Refactor => "refactor",
            Self::CodeReview => "code_review",
            Self::Testing => "testing",
            Self::Implementation => "implementation",
            Self::Release => "release",
            Self::Rollback => "rollback",
            Self::Operations => "operations",
            Self::Documentation => "documentation",
            Self::Meeting => "meeting",
            Self::Sharing => "sharing",
            Self::Announcement => "announcement",
            Self::Notification => "notification",
            Self::Blog => "blog",
        }
    }

    /// Tasks created before classification was introduced use the default type.
    pub fn from_metadata(metadata: &Value) -> Self {
        metadata
            .get(TASK_TYPE_METADATA_KEY)
            .and_then(|value| Self::deserialize(value).ok())
            .unwrap_or_default()
    }
}

impl std::fmt::Display for AgentSchedulerTaskType {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

pub const TASK_TYPE_METADATA_KEY: &str = "task_board.task_type";

pub const TASK_LABEL_IDS_METADATA_KEY: &str = "task_board.label_ids";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskLabelDto {
    pub id: String,
    pub name: String,
    pub color: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default)]
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum AgentSchedulerTaskLabelMutation {
    Create {
        name: String,
        color: String,
        #[serde(default)]
        description: String,
    },
    Update {
        id: String,
        name: Option<String>,
        color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
    },
    Archive {
        id: String,
    },
}

pub const TASK_MODULE_IDS_METADATA_KEY: &str = "task_board.module_ids";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskModuleDto {
    #[serde(flatten)]
    pub definition: AgentSchedulerTaskLabelDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum AgentSchedulerTaskModuleMutation {
    Create {
        name: String,
        color: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        owner: Option<String>,
    },
    Update {
        id: String,
        name: String,
        color: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        owner: Option<String>,
    },
    Archive { id: String },
}

pub const TASK_AFFECTED_VERSION_IDS_METADATA_KEY: &str = "task_board.affected_version_ids";
pub const TASK_RELEASE_IDS_METADATA_KEY: &str = "task_board.release_ids";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum AgentSchedulerTaskReleaseSelection {
    Set { release_id: String, selected: bool },
    Clear,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSchedulerTaskReleaseStatus {
    #[default]
    Unreleased,
    Released,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentSchedulerTaskReleaseFields {
    pub name: String,
    pub color: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    pub status: AgentSchedulerTaskReleaseStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskReleaseDto {
    #[serde(flatten)]
    pub definition: AgentSchedulerTaskLabelDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(default)]
    pub status: AgentSchedulerTaskReleaseStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_date: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskReleaseProgress {
    pub unstarted: usize,
    pub started: usize,
    pub done: usize,
    pub closed: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskReleaseCatalog {
    pub releases: Vec<AgentSchedulerTaskReleaseDto>,
    pub progress: BTreeMap<String, AgentSchedulerTaskReleaseProgress>,
    pub owners: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum AgentSchedulerTaskReleaseMutation {
    Create { #[serde(flatten)] fields: AgentSchedulerTaskReleaseFields },
    Update { id: String, #[serde(flatten)] fields: AgentSchedulerTaskReleaseFields },
    Archive { id: String },
}

/// 选用租户生命周期预设，要求当前已保存的快照仍与编辑时一致。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerSelectWorkflowRequest {
    pub workflow_id: String,
    pub expected_workflow: Option<TaskPoolWorkflowSnapshotDto>,
}

/// Edit one handoff in the project's workflow without changing the tenant preset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerUpdateWorkflowHandoffRequest {
    pub status_key: String,
    pub handoff: vw_api_task::TaskPoolWorkflowStepHandoffDto,
    pub expected_workflow: Option<TaskPoolWorkflowSnapshotDto>,
}

/// Agent Scheduler 项目 workflow 快照响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskBoardWorkflowResponse {
    pub project_id: ProjectId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<TaskPoolWorkflowSnapshotDto>,
}

/// Agent Scheduler 桌面任务板事件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskBoardEventDto {
    pub cursor: i64,
    pub project_id: ProjectId,
    pub task_id: TaskId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_stage: Option<String>,
    pub kind: AgentEventKindDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_status_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_status: Option<AgentTaskStatusDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_status_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_status: Option<AgentTaskStatusDto>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<AgentSchedulerWorkspaceContextDto>,
    #[serde(default)]
    pub payload: Value,
    pub created_at_ms: TimestampMs,
}

/// Agent Scheduler 桌面任务板事件响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskBoardEventsResponse {
    pub cursor: i64,
    pub events: Vec<AgentSchedulerTaskBoardEventDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerProjectActivityCursor {
    pub timestamp_ms: TimestampMs,
    pub task_id: TaskId,
    pub seq_no: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AgentSchedulerProjectActivityKind {
    Created { author: Option<String> },
    StatusChanged { from_status_key: String, to_status_key: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerProjectActivityEntry {
    pub cursor: AgentSchedulerProjectActivityCursor,
    pub task_title: String,
    pub activity: AgentSchedulerProjectActivityKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerProjectActivityPage {
    pub entries: Vec<AgentSchedulerProjectActivityEntry>,
    pub next_cursor: Option<AgentSchedulerProjectActivityCursor>,
}

/// Agent Scheduler 桌面任务板日志条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskLogDto {
    pub task_id: TaskId,
    pub seq_no: i64,
    pub timestamp_ms: TimestampMs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_status_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_from: Option<AgentTaskStatusDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_status_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_to: Option<AgentTaskStatusDto>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_change: Option<AgentSchedulerTaskTitleChangeDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field_changes: Option<AgentSchedulerTaskFieldChangesDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskTitleChangeDto {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskFieldChangesDto {
    pub author: String,
    pub changes: Vec<AgentSchedulerTaskFieldChangeDto>,
    /// Actions without a field value can be skipped by older clients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<AgentSchedulerTaskDetailActivity>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AgentSchedulerTaskDetailActivity {
    SubtaskAdded { task_id: String },
    SubtaskRemoved { task_id: String },
    SubtaskUpdated { task_id: String },
    SubtaskStatusChanged { task_id: String },
    SubtaskArchived { task_id: String },
    SubtaskDeleted { task_id: String },
    SubtaskRestored { task_id: String },
    AttachmentAdded,
    AttachmentRemoved,
    TaskCopied { task_id: String },
    CommentPosted { comment_id: String, reply: bool },
    CommentEdited,
    CommentDeleted,
    ThreadResolved,
    ThreadReopened,
    ReactionChanged { emoji: String, comment: bool, added: bool },
    WorkLogAdded { work_log_id: String },
    WorkLogEdited,
    WorkLogDeleted,
    ReplyStatusChanged { status: crate::AgentSchedulerTaskAgentTurnStatus },
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskFieldChangeDto {
    pub field: AgentSchedulerTaskChangeField,
    pub from: Option<AgentSchedulerTaskChangeValue>,
    pub to: Option<AgentSchedulerTaskChangeValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSchedulerTaskChangeField {
    Labels,
    Modules,
    AffectedVersions,
    Releases,
    StartDate,
    DueDate,
    Assignee,
    Priority,
    TaskType,
    TitleColor,
    Description,
    Resolution,
    ParentTask,
    DuplicateOf,
    SubtaskPhase,
    Followers,
    IssueLinks,
    PullRequests,
    Archived,
    Deleted,
    Estimate,
    RemainingEstimate,
    StartedAt,
    EndedAt,
    CustomProperty(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSchedulerTaskChangeValue {
    Text(String),
    List(Vec<String>),
    Flag(bool),
    TaskType(AgentSchedulerTaskType),
    Resolution(AgentSchedulerTaskResolution),
    DurationSeconds(u64),
    Timestamp(TimestampMs),
    Content,
}

/// Agent Scheduler 桌面任务板日志响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskLogsResponse {
    pub task_id: TaskId,
    pub logs: Vec<AgentSchedulerTaskLogDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub executions: Vec<AgentSchedulerTaskExecutionDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskExecutionDto {
    pub run_id: String,
    pub session_id: String,
    pub directory: Option<String>,
    pub stage: String,
    pub started_at_ms: TimestampMs,
    pub model: Option<String>,
    /// Display identity captured by the execution session when it was bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_binding: Option<vw_api_chat_identity::SessionAgentIdentity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<AgentSchedulerTaskExecutionStepDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskExecutionStepDto {
    pub index: u32,
    pub completed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

/// Agent Scheduler 桌面任务板产物。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskArtifactDto {
    pub task_id: TaskId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    pub kind: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default)]
    pub payload: Value,
    pub created_at_ms: TimestampMs,
}

/// Agent Scheduler 桌面任务板产物响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskArtifactsResponse {
    pub task_id: TaskId,
    pub artifacts: Vec<AgentSchedulerTaskArtifactDto>,
}

/// Agent Scheduler 桌面任务板命令响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerCommandResponse {
    pub accepted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<AgentSchedulerTaskBoardTaskDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<AgentSchedulerTaskBoardEventDto>,
}

/// Agent Scheduler 任务板批量命令请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerBulkCommandRequest {
    pub commands: Vec<AgentSchedulerCommandRequest>,
    #[serde(default)]
    pub stop_on_error: bool,
}

/// Agent Scheduler 任务板批量命令响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerBulkCommandResponse {
    pub accepted: u32,
    pub rejected: u32,
    pub results: Vec<AgentSchedulerCommandResponse>,
}

/// Agent Scheduler 任务元数据更新请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskMetadataUpdateRequest {
    pub patch: AgentSchedulerTaskMetadataPatchDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Agent Scheduler 任务元数据更新响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskMetadataUpdateResponse {
    pub task: AgentSchedulerTaskBoardTaskDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<AgentSchedulerTaskBoardEventDto>,
}

/// Agent Scheduler 旧任务导入请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerLegacyImportRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<TaskPoolWorkflowSnapshotDto>,
    pub tasks: Vec<AgentSchedulerLegacyTaskImportDto>,
    #[serde(default)]
    pub dry_run: bool,
}

/// Agent Scheduler 旧任务导入响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerLegacyImportResponse {
    pub imported: u32,
    pub skipped: u32,
    #[serde(default)]
    pub tasks: Vec<AgentSchedulerTaskBoardTaskDto>,
    #[serde(default)]
    pub events: Vec<AgentSchedulerTaskBoardEventDto>,
}

/// Agent Scheduler 唤醒请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerWakeRequest {
    pub now_ms: TimestampMs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_concurrent: Option<u32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub auto_promote_pool_tasks: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Agent Scheduler 唤醒响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerWakeResponse {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dispatched_runs: Vec<AgentSchedulerDispatchedRunDto>,
    pub dispatched: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outbox_message_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerDispatchedRunDto {
    pub task_id: String,
    pub run_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outbox_message_id: Option<String>,
}

/// Agent Scheduler outbox drain 请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerOutboxDrainRequest {
    pub now_ms: TimestampMs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

/// Agent Scheduler outbox drain 响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentSchedulerOutboxDrainResponse {
    pub claimed: usize,
    pub messages: Vec<AgentOutboxMessageDto>,
}
